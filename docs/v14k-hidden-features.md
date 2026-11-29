# V-1-4K の未使用・隠し機能（公式 PDF + Companion 比較）

「未文書クエリ」という言葉は正確ではなかったので、まず整理する。

- **公式 PDF に記載があるが Companion が使っていないもの** — 本ドキュメントの主対象。実装されているかは実機次第。
- **簡易制御コマンドが無く、SysEx（LAN では `DTH` / `RQH`）でしか触れないもの** — 公式 PDF にアドレスだけ載っている領域。
- **本当に未文書の挙動** — 例: `QAUXLV` の応答が `Q` 付きで返る、`GRCH`/`AMCH`/`SPCH`/`AUXCH` に `ACK;` が付かない、`ROISW` が状態を返さない。実機でしか確定できない。

根拠: [LAN/RS-232 Basic Control Commands eng02](https://static.roland.com/assets/media/pdf/LAN_RS-232_Basic_Control_Commands_eng02_W.pdf)（V-1-4K 列）、[V-1-4K Remote Control Guide eng01](https://static.roland.com/assets/media/pdf/V-1-4K_Remote_Control_eng01_W.pdf)（SysEx アドレスマップ）、[companion-module-roland-v1-4k](https://github.com/bitfocus/companion-module-roland-v1-4k)（MIT）。

## 1. 三層の構造

| 層 | 内容 | 例 |
|---|---|---|
| A. 公式にあるが Companion 未使用の簡易コマンド | メーター 5 系統、Graphics Presenter 5 種、`QVISRC`/`QVIST`/`QBSY`、各種 `Q…` | `MTRLV:PFL;` `GPSC:CONTENT1;` `QVISRC:0;` |
| B. 簡易コマンドが無く SysEx のみ | パネルボタン、内部スイッチ、フェーダーベース、ワイプ種別/方向、PinP タイプ/サイズ/クロップ、EDID/スケーラー、EQ/GEQ/コンプ、AUX センド、メモリのセーブ/初期化/フェード、パネルロック | `DTH:0B0000,01;` `RQH:001204,000001;` |
| C. 未文書の挙動 | `QAUXLV`/`QAUXCH` は Q 付き応答、`GRCH`/`AMCH`/`SPCH`/`AUXCH` は ACK 無し、`ROISW` は状態を返さない | 実機検証が必要 |

## 2. 簡易制御コマンドの全量（V-1-4K 欄のみ）

実装済みのものは `roland_core::devices::v14k::command` に対応するビルダーがある。`—` は V-1-4K 欄が無い（非対応）。

### VIDEO

| set | query | 範囲 | 備考 |
|---|---|---|---|
| `PGM:a;` | `QPGM;` | HDMI1–5, STILL1–2, INPUT1–8 | 応答は `PGM:a,b;`（b=INPUT） |
| `PST:a;` | `QPST;` | 同上 | |
| — | `QVISRC:a;` | a=0–15 | 応答 `VISRC:a,b;` b=HDMI1–5/STILL1–2/INPUT1–8/BLACK。**未使用** |
| — | `QVIST:a;` | a=HDMI1–5 | 応答 `VIST:a,b;` b=NOSIGNAL/DETECTED/UNSUPPORTED。**未使用** |
| `VFL:a;` | `QVFL;` | 0–4095 | |
| `ATO;[a[,b]]` | `QATG;` | b=-1, 0–40 | -1 は `TIM` 設定 |
| `CUT;[a]` | — | | |
| `FTB;[a]` | `QFTB;` | OFF/ON | 応答は OFF/ON/FADEIN/FADEOUT |
| `VIS:a,b;` | `QVIS:a;` | a=INPUT1–8, b=HDMI/STILL1–2/BLACK/N/A | |
| `VOS:a,b;` | `QVOS:a;` | a=HDMI3–4, b=PGM/PVW/INPUT1–8 | |
| `TRS:a;` | `QTRS;` | MIX/WIPE | |
| `TIM:a,b;` | `QTIM:a;` | a=MIX/WIPE/**DSK1**/OUTPUTFADE、b=0–40 | `QTIM` の応答は `DSK` 表記 |
| `PPS:a[,b];` | `QPPS:a;` | a=PinP1, b=OFF/ON | 状態は params[1] |
| `PPW:a[,b];` | `QPPW:a;` | 同上 | |
| `PIP:a,h,v;` | `QPIP:a;` | h,v=-500–500 | |
| `DSK:a[,b];` | `QDSK:a;` | a=DSK1, b=OFF/ON | |
| `DVW:a[,b];` | `QDVW:a;` | 同上 | |
| `DSS:a,b;` | `QDSS:a;` | a=DSK1, b=HDMI1–5/STILL1–2/INPUT1–8 | 応答に c=INPUT |
| `KYL:a,b;` | `QKYL:a;` | b=0–255 | **Companion 未使用** |
| `KYG:a,b;` | `QKYG:a;` | b=0–255 | **Companion 未使用** |
| `SPS:a[,b];` | `QSPS:a;` | a=SPLIT1 | |
| `SPT:a,b,c[,d];` | `QSPT:a;` | 各 -500–500 | **Companion 未使用の query** |
| `ROISW:a;` | `QROISW;` | OFF/ON | 状態を返さない |
| `ROIZM:a,b;` | `QROIZM:a;` | b=1000–4000 | |
| `ROIPT:a,b,c;` | `QROIPT:a;` | b=±1920, c=±1080 | |

### AUDIO

| set | query | 範囲 |
|---|---|---|
| `AOS:a,b;` | `QAOS:a;` | a=HDMI1–5/XLR1/USB/PHONES, b=MAIN/AUX1–2/MONITOR |
| `IAL:a,b;` | `QIAL:a;` | b=-INF, -800–100 |
| `IAM:a[,b];` | `QIAM:a;` | |
| `IAS:a[,b];` | `QIAS:a;` | |
| `ADT:a,b;` | `QADT:a;` | b=0–5000 |
| `HPF:a,b;` | `QHPF:a;` | |
| `GATE:a,b;` | `QGATE:a;` | |
| `OAL:a,b;` | `QOAL:a;` | a=MAIN/AUX1–2/USB |
| `OAM:a,b;` | `QOAM:a;` | |
| `ATM;[a]` | `QATM;` | |

### METER（Companion 未使用・今回の最大の未回収領域）

| query | 引数 | 応答 | 備考 |
|---|---|---|---|
| `MTRLV:a;` | PFL / AFL | `MTRLV:a0,…;ACK;` | 22ch（XLR-L/R, USB-L/R, HDMI1–5 L/R, MAIN-L/R, AUX1–2 L/R, USB-L/R） |
| `MTRCH:a;` | 0–21 | `MTRCH:a,b;ACK;` | b=チャンネル名 |
| `GRLV;` | — | `GRLV:a0,…;ACK;` | コンプレッサ GR 10ch |
| `GRCH:a;` | 0–9 | `GRCH:a,b;` | **ACK 記載なし** |
| `AMLV;` | — | `AMLV:a0,…;ACK;` | オートミックス 7ch |
| `AMCH:a;` | 0–6 | `AMCH:a,b;` | **ACK なし** |
| `SPLV;` | — | `SPLV:a0,…;ACK;` | Sig/Peak 11ch |
| `SPCH:a;` | 0–10 | `SPCH:a,b;` | **ACK なし** |
| `AUXLV:a;` | AUX1 / AUX2 | **`QAUXLV:a0,…;ACK;`** | **Q 付き応答**、14ch |
| `AUXCH:a;` | 0–13 | **`QAUXCH:a,b;`** | Q 付き・ACK なし |

PDF 内のレンジ矛盾: `MTRLV` は「a0–a20」だが内訳は 22ch（`MTRCH` の 0–21 が正）。`AUXLV` は「a0–a21」だが内訳は 14ch（`AUXCH` の 0–13 が正）。

### CONTROL / CAMERA / GP / SYSTEM

| set | query | 備考 |
|---|---|---|
| `MEM:a;` | `QMEM;` | MEMORY1–8 |
| — | `TLY;` | 15ch、値 0–3 |
| `ASW;[a]` | `QASW;` | |
| `INSC:a;` | — | NORMAL/REVERSE/RANDOM（現在値の取得コマンド無し） |
| `CAMPT:a,b,c;` | — | |
| `CAMPTS:a,b;` | `QCAMPTS:a;` | 応答 `CPTS:a,b;` |
| `CAMZM:a,b;` / `CAMZMR:a;` | — | |
| `CAMFC:a,b;` | — | |
| `CAMAFC:a,b;` | `QCAMAFC:a;` | 応答 `CAFC:a,b;` |
| `CAMAEP:a,b;` | `QCAMAEP:a;` | 応答 `CAEP:a,b;` |
| `CAMPR:a,b;` | `QCAMPR:a;` | 応答 `CPR:a,b;` |
| `GPNC;` / `GPSC:a;` / `GPHF;` / `GPHB;` / `GPOA;` | **なし** | CONTENT1–124、状態を読む手段なし |
| `ACS;` | — | ACK 要求 |
| — | `VER;` | |
| — | `QBSY;` | 応答 `BSY:OFF/ON;`（ACK 記載なし） |
| `HDCP:a;` | `QHDCP;` | 応答 `HCP:a;` |
| `TPT:a;` | `QTPT;` | OFF/COLORBAR |
| `TTN:a[,b,c];` | `QTTN;` | OFF/-20/-10/0dB、b,c=500/1k/2kHz |

### 非対応（V-1-4K 欄なし）

`AUX`、`FRZ`、`PIS`/`QPIS`、`STO`、ストリーム/録画系、V.PLAYER/SRT 系、オーディオプレイヤー系、マクロ（`MCREX`/`QMCRST`）、シーケンサー 7 種、`GPO`、`MEMSC`、`PPSC`、`DSKSC`、`SFIM`、`EXRC`、`STLK`、`VOCH`、`RVB`。

## 3. SysEx（DTH / RQH）でしか触れない領域

アドレスは 3 バイト。`DTH:<addr>,<val>;` で書き、`RQH:<addr>,<size>;` で読む。

### Video（00H）

| アドレス | 内容 | 範囲 | 簡易コマンド |
|---|---|---|---|
| `00 00 08–0B` | ROI 1–4 ASSIGN | HDMI1–5/STILL1–2/BLACK/N/A | **なし**（`VIS` は INPUT1–8 のみ） |
| `00 00 10–11` | HDMI OUT 3/4 ASSIGN FADE TIME | 0.0–2.0 s | **なし** |
| `00 01–05 xx 00` | DYNAMIC RANGE | AUTO/SDR/HDR(PQ)/HDR(HLG) | **なし** |
| `00 01–05 xx 01` | EDID | 15 種（1080i〜2160p60、YUV420 含む） | **なし** |
| `00 01–05 xx 02–03` | ZOOM | 10.0–1000.0 % | **なし** |
| `00 01–05 xx 04` | SCALING TYPE | FULL/LETTER BOX/CROP/DOT BY DOT/MANUAL | **なし** |
| `00 01–05 xx 05–10` | MANUAL SIZE / POSITION H・V | ±19200 / ±10800 | **なし** |
| `00 0B 02` | WIPE TYPE | 9 種（H/V/四隅/H-V CENTER/BOX） | **なし** |
| `00 0B 04` | WIPE DIRECTION | NORMAL/REVERSE/ROUND TRIP | **なし** |
| `00 0B 05` | WIPE BORDER COLOR | 9 色 + SOFT EDGE | **なし** |
| `00 0C 02` | PinP&KEY TYPE | PinP/LUM-W/LUM-B/CHROMA | **なし** |
| `00 0C 07–08` | PinP SIZE | 0.0–100.0 % | **なし** |
| `00 0C 09–0C` | CROPPING H/V | 0.0–100.0 % | **なし** |
| `00 0C 0D–14` | BORDER COLOR/RGB/WIDTH | | **なし** |
| `00 0C 15–1A` | VIEW POSITION / VIEW ZOOM | ±50.0 % / 100.0–400.0 % | **なし** |
| `00 0C 1B–1E` | KEY LEVEL/GAIN | 0–255 | `KYL`/`KYG` は DSK 用で別 |
| `00 0C 22–2C` | HUE/SATURATION/VALUE と WIDTH | | **なし** |
| `00 0F 01` | SPLIT TYPE | SPLIT V/H | **なし** |
| `00 0F 08–0F` | SPLIT BORDER COLOR/RGB/WIDTH | | **なし** |
| `00 10 04` | DSK TYPE | LUM-W/LUM-B | **なし** |
| `00 10 09–0A` | DSK MIX LEVEL | 0–255 | **なし** |
| `00 12 04` | **FADER BASE** | UPPER/LOWER | **なし** |
| `00 12 00/01` | PGM/PST SELECT | 00–0F（BLACK 含む） | あり（`PGM`/`PST`） |

### Audio（01H）

| アドレス | 内容 | 簡易コマンド |
|---|---|---|
| `01 00 00–02` | AUDIO KNOB ASSIGN（AUDIO IN / USB OUT / MAIN） | **なし** |
| `01 01–07 xx 00–01` | DIGITAL GAIN −42.0〜+42.0 dB | **なし** |
| `01 01–07 xx 06` | MONO（OFF/L/R/LR） | **なし** |
| `01 01–07 xx 0A` | MAIN SEND | **なし** |
| `01 01–07 xx 0C–0E` | ノイズゲート SW/しきい値/リリース | SW のみ（`GATE`） |
| `01 01–07 xx 0F–14` | コンプレッサ SW/しきい値/レシオ/アタック/リリース/メイクアップ | **なし** |
| `01 01–07 xx 16` | HPF 周波数 20 Hz–1 kHz | SW のみ（`HPF`） |
| `01 01–07 xx 17–21` | 4 バンド EQ | **なし** |
| `01 21` / `01 22` / `01 24` | MAIN/AUX1/AUX2 バス（LEVEL/MUTE/SOLO/DELAY/EQ/COMP/GEQ 15 バンド） | LEVEL/MUTE のみ（`OAL`/`OAM`） |
| `01 23` / `01 25` | AUX センドレベル・送出ポイント（DRY/PRE/POST） | **なし** |
| `01 27` | MONITOR BUS | **なし** |
| `01 30 00–07` | AUDIO FOLLOW / DSK FOLLOW | **なし** |
| `01 31 01–07` | オートミックス入力 ENABLE | **なし** |
| `01 31 08–0E` | オートミックス WEIGHT 0–100 % | **なし** |

### System（02H）・Command（0AH）・Panel（0BH）・Tally（0CH/0DH/60H）

| アドレス | 内容 | 簡易コマンド |
|---|---|---|
| `02 01 05` | **PANEL OPERATION**（A/B か PGM/PST か） | **なし** |
| `02 01 06–07` | CUT/AUTO SW ASSIGN | **なし** |
| `02 01 09` | **OUTPUT FADE TIME** 0.0–4.0 s | **なし** |
| `02 01 0B` | LED DIMMER | **なし** |
| `02 01 11` | MULTI-VIEW LAYOUT | **なし** |
| `02 02 00–25` | **PANEL LOCK**（クロスポイント〜CONTROL ノブ〜CAPTURE まで 38 項目） | **なし** |
| `02 03 00–03` | MEMORY START UP / PROTECT / **MEMORY FADE TIME** | **なし** |
| `02 03 04–14` | LOAD PARAMETERS（メモリ呼出の対象選択） | **なし** |
| `02 04 00–07` | MEMORY EXIST（読取専用） | **なし** |
| `02 08 04–0B` | **INPUT SCAN 1–8 TIME**（OFF, 1–120 秒） | **なし** |
| `02 51–55 xx 00–2C` | CAMERA PROTOCOL/IP/LOGIN/PASSWORD/PORT | **なし** |
| `0A 00 01` | **MEMORY SAVE Trigger** | **なし** |
| `0A 00 02` | **MEMORY INITIALIZE Trigger** | **なし** |
| `0A 00 04` | **Memory Fading**（読取専用） | **なし** |
| `0A 05 00–05` | スチル キャプチャ/削除 | SysEx のみ（Companion は `DTH` で実装） |
| `0B 00 00–25` | **パネルボタン**（PGM/A 1–8, PST/B 1–8, PAD SELECT, PAD 1–8, TRANSITION/CUT/AUTO, PinP&KEY, SPLIT, CONTROL 1/2, CAPTURE IMAGE, DSK PVW/PGM, MENU, ENTER, OUTPUT FADE） | **なし** |
| `0B 04 00–3F` | **内部スイッチ**（PGM 1–8, PST 1–8, PAD 1–8, PAD A-1〜D-8） | **なし** |
| `0C 00 00–0E` | タリー（読取専用） | `TLY` |
| `0C 01 00` | **TALLY AUTO SEND** | **なし**（Companion も使用） |
| `0D 00–04 xx 01` | **CAMERA PRESET STORE** | **なし**（`CAMPR` は呼出のみ） |
| `60 xx yy` | MEMORY 1–8 NAME（8 文字） | **なし**（読取も書込も SysEx） |
| `10H–1FH` | メモリ 1–8 のパラメータスナップショット | **なし**（推定） |

## 4. Companion との差分（要点）

- **設定したのに一度も読まない**: `VIS`（`QVIS`）、`TIM`（`QTIM`）、`ROIZM`/`ROIPT`、`IAL`/`OAL`/`ADT`/`HPF`/`GATE`/`IAS`、`TPT`/`TTN`、カメラ 4 種の Q 系。
- **解析するのに要求しない**: `QIAM`/`QOAM`（音声ミュート変数が永久に空）、`QHDCP`、`0A0003`（最後にロードしたメモリ）。
- **ログイン後 1 回だけ**: メモリ名 64 本。以後は再取得しない。
- **丸ごと未使用**: METER 10 コマンド、GP 5 コマンド、`QVISRC`/`QVIST`、`QBSY`、パネル/内部スイッチ、パネルロック、メモリのセーブ/初期化/フェード、プリセットストア、メモリ名の書き込み。
- **楽観更新の非対称**: `ROISW` だけローカル更新し、`PPS`/`DSK`/`FTB` 等のトグルは更新しない。

## 5. 隠し機能候補（優先度順）

| # | 機能 | 手段 | 価値 | リスク |
|---|---|---|---|---|
| 1 | オーディオメーター（22ch） | `MTRLV:PFL;` ほか | Stream Deck にレベル表示、無音検知、自動ダッキング | `QAUXLV` の Q 付き応答、ACK 無し系の扱い |
| 2 | フェーダーベース / パネル操作モード | `RQH:001204,000001;`, `RQH:020105,000001;` | `VFL` の数値の意味が確定する | 低 |
| 3 | ワイプ種別・方向・ボーダー | `DTH:000B02,xx;` ほか | `TRS` の 2 値では届かない演出切替 | メモリ呼出で上書きされる |
| 4 | PinP のタイプ・サイズ・クロップ | `00 0C 02–0C` | サイズ 4 段プリセット、クロマキー調整 | 複数バイト値のエンコード |
| 5 | パネルボタンエミュレーション | `DTH:0B00xx,01/00;` | CONTROL 1/2・MENU/ENTER・CAPTURE まで外部から | 押下/離しの間隔、MENU 中の `ERR:4` |
| 6 | 内部スイッチ（PAD 32 個） | `DTH:0B04xx,01/00;` | ページ切替なしで任意パッド発火 | 内部バスとパネル押下の等価性が不明 |
| 7 | メモリのセーブ/初期化/フェードタイム | `DTH:0A0001,xx;`, `DTH:0A0002,xx;`, `DTH:020303,xx;` | 「保存」ボタン、プリセット運用 | 破壊的（UI で確認必須） |
| 8 | パネルロック | `DTH:0202xx,01;` | 本番中の誤操作防止、ロック状態表示 | ロック中はパネルエミュレーションも効かない可能性 |
| 9 | EDID / スケーラー | `RQH:0001xx...` | 入力解像度の切替を外部から | EDID 変更で映像が一瞬落ちる |
| 10 | EQ / GEQ / コンプ / AUX センド | `01 01–07 xx 17–21`, `01 23` | マイクごとの音声プリセット | メモリ対象、読み書きが長い |
| 11 | メモリ内容の直接読み出し | `RQH:100000,000012;` | 呼出前のプリセット確認 | 内部構造が 00H/01H と同一という推定 |
| 12 | Graphics Presenter | `GPNC;` `GPSC:n;` `GPOA;` | テロップ ON AIR・素材送り | 状態を読む手段が無い |
| 13 | カメラ設定の読み書き | `02 51–55 xx`、`0D xx 01` | プリセット保存、プロトコル差し替え | 認証情報を含む領域 |

## 6. 応答の落とし穴（実装に反映済み）

- `AUXLV` / `AUXCH` の応答は **`QAUXLV:` / `QAUXCH:`**。`Q` を落として待つとタイムアウトする。
- `GRCH` / `AMCH` / `SPCH` / `AUXCH` の応答に **`ACK;` が無い**。
- `MTRLV` / `AUXLV` のレンジ表記は内訳と矛盾（22ch / 14ch が正）。
- `QTIM` の引数は `DSK1`、応答は `DSK`。
- `RQH` の複数バイト応答の並びは PDF に明記が無い。まず `000001` で 1 バイト読み、形式を確認してから広げる。

## 7. 実機で確認する順序

`examples/v14k_hwcheck.rs` に以下のプローブを追加した（`--hidden` で実行）。

1. `MTRLV:PFL;` — メーターが返るか（ここが通れば隠し機能の大半が現実になる）
2. `RQH:001204,000001;` — フェーダーベース
3. `RQH:000B02,000001;` — ワイプ種別
4. `RQH:020200,000001;` — パネルロック
5. `DTH:0B0000,01;` → `DTH:0B0000,00;` — パネルボタン（PGM/A 1 が点灯するか）
6. `DTH:0B001E,01;` — CONTROL 1
7. `RQH:000C02,000001;` / `RQH:000C07,000002;` — PinP タイプ/サイズ
8. `QBSY;` / `QIAL:XLR1;` / `QAUXLV:AUX1;` — 照会系と Q 付き応答の確認
9. `RQH:0A0000,000005;` — メモリのロード/セーブ/フェード
10. `RQH:020303,000001;` — メモリフェードタイム
11. `RQH:100000,000012;` — メモリ内容の直接読み出し
12. `GPOA;` — GP が実装されているか（ACK の有無）

判定は「値が返る=実装済み」「`ERR:0/4/5`=構文・文脈・範囲」「無応答=未実装」。無応答は timeout で判定する。
