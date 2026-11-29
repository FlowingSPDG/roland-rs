# V-1-4K 操作インベントリ

本体パネル、簡易制御コマンド、Companion モジュール、`roland-rs` の API、Stream Deck プラグインの対応表。
プラグイン実装（`streamdeck-roland-v1-4k`）はこの表を仕様とする。

凡例: **K** = キー、**E** = ダイヤル（Encoder）、**T** = タッチ。Companion は
[bitfocus/companion-module-roland-v1-4k](https://github.com/bitfocus/companion-module-roland-v1-4k) v0.1.5。

## 1. 本体パネル

| パネル操作子 | 機能 | 対応コマンド |
|---|---|---|
| PGM/A クロスポイント 1–8 | PGM/A バスへソース選択（赤点灯） | `PGM:INPUT n;` |
| PST/B クロスポイント 1–8 | PST/B バスへソース選択（緑点灯） | `PST:INPUT n;` |
| [CUT] | 瞬時切替 | `CUT;` |
| [AUTO] | 効果付き自動切替 | `ATO;` |
| [TRANSITION] | MIX / WIPE 選択 | `TRS:` |
| ビデオフェーダー（T バー） | PGM/PST 手動切替 | `VFL:` |
| [OUTPUT FADE] | 出力フェード（点灯=完了 / 点滅=実行中） | `FTB;` |
| DSK [LEVEL] [GAIN] | キーの透過度・エッジぼかし | `KYL:` / `KYG:` |
| DSK [PVW] [PGM] | DSK プレビュー / 本線 | `DVW:` / `DSK:` |
| [PinP & KEY] | PinP・キー合成 ON/OFF | `PPS:` / `PPW:` |
| [SPLIT] | スプリット合成 ON/OFF | `SPS:` |
| [CONTROL 1] [CONTROL 2] | PinP 位置/サイズ、SPLIT 位置/境界 | `PIP:` / `SPT:` |
| [CAPTURE IMAGE] | 静止画キャプチャー | `DTH:0A05xx` |
| [SELECT] + ASSIGNABLE PADS 1–8 | パッドバンク A–D、32 機能（カメラ/音声/メモリ等） | 個別コマンドの組み合わせ |
| AUDIO IN / USB OUT / MAIN つまみ | レベル調整 | `IAL:` / `OAL:` |
| [MENU] / [VALUE] | メニュー操作（HDMI OUT 5 のマルチビューにのみ表示） | 代替はパネル SysEx（未確認） |

## 2. コマンド ↔ Rust API ↔ Companion ↔ プラグイン

| 機能 | 簡易制御コマンド | Rust API (`roland_core::devices::v14k::command`) | Companion アクション | プラグイン |
|---|---|---|---|---|
| PGM ソース | `PGM:<src>;` | `pgm(Source)` | `select_pgm` | K: Select PGM |
| PST ソース | `PST:<src>;` | `pst(Source)` | `select_pst` | K: Select PST |
| CUT | `CUT;[src]` | `cut()` / `cut_to(Source)` | `cut` / `cut_source` | K: CUT |
| AUTO | `ATO;[src[,time]]` | `auto()` / `auto_to` / `auto_to_timed` | `auto_take*` | K: AUTO |
| トランジション種別 | `TRS:` | `transition_kind` | `set_transition_type` | K: Transition |
| トランジション時間 | `TIM:` | `transition_time` | `set_transition_time` | **E: Transition Time** |
| 映像フェーダー | `VFL:` | `video_fader` | `set_video_fader` | **E: Fader**（押下=CUT、T=AUTO） |
| 出力フェード | `FTB;[ON\|OFF]` | `output_fade_toggle` / `output_fade` | `output_fade_*` | K: FTB |
| PinP PGM/PVW | `PPS:` / `PPW:` | `pinp_pgm*` / `pinp_pvw*` | `pinp_pgm_*` / `pinp_pvw_*` | K: PinP / E: PinP Position（押下=トグル） |
| PinP 位置 | `PIP:` | `pinp_position` | `pinp_position` | **E: PinP Position**（T=軸切替） |
| DSK PGM/PVW | `DSK:` / `DVW:` | `dsk_pgm*` / `dsk_pvw*` | `dsk_pgm_*` / `dsk_pvw_*` | K: DSK / E: DSK（押下=トグル） |
| DSK フィルソース | `DSS:` | `dsk_source` | `dsk_source` | K: DSK |
| DSK レベル/ゲイン | `KYL:` / `KYG:` | `dsk_level` / `dsk_gain` | `dsk_level` / `dsk_gain` | **E: DSK Level**（T=レベル↔ゲイン） |
| SPLIT | `SPS:` | `split*` | `split_*` | K: SPLIT |
| SPLIT 位置 | `SPT:` | `split_position` | `split_position` | **E: SPLIT Position** |
| ROI モード | `ROISW:` | `roi_mode` | `roi_mode*` | K: ROI Mode / E 押下 |
| ROI ズーム | `ROIZM:` | `roi_zoom` | `roi_zoom` | **E: ROI Zoom**（T=ROI 選択） |
| ROI 位置 | `ROIPT:` | `roi_position` | `roi_position` | **E: ROI Position**（T=軸切替） |
| 入力アサイン | `VIS:` | `input_assign` | `input_assign` | K: Input Assign |
| 出力アサイン | `VOS:` | `output_assign` | `output_assign` | K: Output Assign |
| 入力レベル | `IAL:` | `audio_input_level` | `audio_input_level` | **E: Audio Level**（T=ソロ） |
| 入力ミュート/ソロ | `IAM:` / `IAS:` | `audio_input_mute*` / `audio_input_solo*` | 同名 | E 押下 / K |
| HPF / ゲート / ディレイ | `HPF:` `GATE:` `ADT:` | 同名 | 同名 | K: Audio Input |
| 出力レベル/ミュート | `OAL:` / `OAM:` | 同名 | 同名 | **E: Audio Level** / K |
| 音声出力アサイン | `AOS:` | `audio_output_assign` | `audio_output_assign` | K: Audio Output |
| オートミックス | `ATM:` | `auto_mixing*` | `auto_mixing_*` | K: Auto Mixing |
| メモリ呼出 | `MEM:` | `load_memory` | `load_memory` | K: Memory 1–8 |
| オートスイッチング | `ASW:` | `auto_switching*` | `auto_switching_*` | K: Auto Switching |
| 入力スキャン順 | `INSC:` | `input_scan` | `input_scan` | K: Auto Switching |
| カメラ PT/ズーム/フォーカス | `CAMPT` `CAMZM` `CAMFC` | `camera_*` | `camera_*` | K: Camera（押下中のみ動作） |
| カメラ AF/AE/プリセット | `CAMAFC` `CAMAEP` `CAMPR` | 同名 | 同名 | K: Camera |
| スチル キャプチャ/削除 | `DTH:0A05xx` | `capture_still` / `delete_still` | `capture_still` / `delete_still` | K: Still |
| HDCP | `HDCP:` | `hdcp` | `hdcp_set` | K: System |
| テストパターン/トーン | `TPT:` / `TTN:` | 同名 | 同名 | K: System |
| 任意コマンド | — | `V14kCommand` を直接 | `custom_command` | K: Custom |
| タリー | `DTH:0C0100,01;` + `TLY;` | `tally_auto_send_on` / `tally` | 購読 + ポーリング | キー画像（赤/緑/上下） |
| 機種/バージョン | `VER;` | `ver()` | 変数 `model` / `version` | PI に表示 |

## 3. Companion との差分

Companion はキー操作のみ（62 アクション、16 フィードバック、45 変数、77 プリセット）。本プラグインは
これに加えて **ダイヤル 9 種**（フェーダー / 時間 / DSK / PinP / SPLIT / ROI×2 / 音声 / カメラ）と
**タッチ操作**（軸切替・対象切替・トグル）を提供する。

Companion のプリセット構成から読み取れる優先度は、PGM/PST 選択（30）> 出力アサイン（20）>
スチル（10）> メモリ（8）> トランジション（5）。プラグインの初期アクションもこの順に揃える。

## 4. プラグインのフィードバック

| 対象 | 表示 |
|---|---|
| ソースキー | タリー（PGM=赤、PST=緑、両方=上下分割）。`tally_check` で off/pgm/pst/both を選択 |
| PGM/PST キー | 選択中ソースを点灯 |
| AUTO / FTB / DSK / PinP / SPLIT / ROI | 実行中・オンエアを色で表示 |
| メモリキー | 現在のメモリを点灯 |
| 出力アサインキー | 現在の割当を点灯 |
| ダイヤル | 現在値（フェーダー 0–4095、時間 0.0–4.0 s、DSK 0–255、位置 ±50.0 %、ROI ズーム 100–400 %、音声 −80.0〜+10.0 dB / −INF） |
| PI | 接続状態（Connected / Retrying n s / Auth failure）、機種・バージョン |
