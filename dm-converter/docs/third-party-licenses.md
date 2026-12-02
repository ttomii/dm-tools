# Third-party software

本製品が直接利用するRustクレートは以下です。配布前に`Cargo.lock`を基準に
推移依存を含むライセンス監査を再実行してください。

| Package | Purpose | License |
| --- | --- | --- |
| clap | CLI引数解析 | MIT OR Apache-2.0 |
| encoding_rs | Shift_JISデコード | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| rusqlite | SQLiteアクセス | MIT |
| libsqlite3-sys / SQLite bundled | SQLiteリンク | MIT / Public Domain |
| thiserror | エラー型 | MIT OR Apache-2.0 |

# PMTiles生成で利用するRustクレート

- `pmtiles` Rust crate: MIT OR Apache-2.0
- `proj4rs`: MIT OR Apache-2.0
- `prost`: Apache-2.0
- `geo`: MIT OR Apache-2.0
- `rstar`（ポリゴン外接矩形の空間インデックス）: MIT OR Apache-2.0

# dm-rasterize のライセンス

| クレート | 用途 | ライセンス |
| --- | --- | --- |
| `ml2drender`（固定リビジョン `f515ee19244d37f3f9d75d70829298f12dcc27e8`） | CPU 描画 | [BSD-3-Clause](https://github.com/Kanahiro/ml2drender/blob/f515ee19244d37f3f9d75d70829298f12dcc27e8/LICENSE) |
| `png` | PNG エンコード | MIT OR Apache-2.0 |
| `chrono`（`dm-progress` 経由） | 進捗の終了予定時刻 | MIT |
| `clap`, `pmtiles`, `rayon`, `serde_json`, `tempfile` | CLI、PMTiles の入出力、並列処理、JSON、一時ファイル | MIT OR Apache-2.0 |
| `jpeg-encoder`（`ml2drender` の推移依存） | JPEG エンコード | (MIT OR Apache-2.0) AND IJG |
| `unicode-normalization`, `unicode-ident`（推移依存） | Unicode 正規化、識別子判定 | (MIT OR Apache-2.0) AND Unicode-3.0 |

Windows 配布パッケージには、第三者ライセンスと謝辞を `THIRD_PARTY_LICENSES-dm-rasterize.txt` にまとめて同梱します。
選択式のライセンスは収録ファイルの一覧に採用した条件を記載します。
`dm-rasterize.exe` を単体で配布する場合も、このファイルを添付してください。

- `ml2drender` の `LICENSE` にある著作権表示、条件、免責条項を同梱します。
- `jpeg-encoder` の `LICENSE-IJG` を同梱し、実行ファイルのみを配布する場合は付属文書に
  “this software is based in part on the work of the Independent JPEG Group” と記載します。
- `unicode-normalization` と `unicode-ident` は、選択した MIT または Apache-2.0 の本文に加え、
  固定バージョンの `LICENSE-UNICODE` に記載された著作権表示と許諾条項を同梱します。

`dm-preview`のJavaScript依存と同梱MapLibre資材のライセンスは
[`../../dm-preview/THIRD_PARTY_LICENSES`](../../dm-preview/THIRD_PARTY_LICENSES)を
参照してください。
