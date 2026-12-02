# dm-tools

DMファイルを扱うツール群です。

- `dm-converter`: DMファイルをGeoPackageまたはPMTilesへ変換するRust CLI
- `dm-preview`: `dm-converter`が生成したMapLibre出力をプレビューするNode.js CLI

## 動作要件

変換CLIをソースコードからビルドする場合は、Rust 1.90以降が必要です。
MapLibre出力をプレビューする場合は、Node.js 22以降とWebブラウザが必要です。

## クイックスタート

```bash
cd dm-converter
cargo build --release

target/release/dm-converter convert ./dm-data ./result.gpkg
target/release/dm-converter convert ./dm-data ./pmtiles --format pmtiles --layer-name dm
# 既存PMTilesの指定レベル・ズームだけ更新
target/release/dm-converter update-tiles ./pmtiles/dm.gpkg ./pmtiles/dm.pmtiles --map-level 10000 --min-zoom 15 --max-zoom 15
```

実行ファイルは`target/release/dm-converter`に生成されます。入力には単一の
`.dm`ファイル、またはDMファイルを含むディレクトリを指定できます。
GeoPackageを作る場合は`.gpkg`ファイルを、PMTilesを作る場合は
出力ディレクトリを指定します。

Windows向け配布物のビルドには、ラスタ生成CLIを含むため Rust 1.100 以降が必要です。
2.3.0 の Windows 配布ビルドは Rust 1.100.1 と Bun 1.4.5 を使用します。
Windows向けリリースビルドの手順は
[dm-converter README](dm-converter/README.md)を参照してください。

`--build-dir`でBunの一時ファイルを置くビルド作業ディレクトリを指定できます。

```bash
bash build-windows.sh --build-dir /tmp/dm-tools-build
```

配布物は従来どおり`dist/dm-tools-windows-x64.zip`に生成されます。

## 利用方法

### DM変換

```bash
dm-converter convert INPUT OUTPUT [OPTIONS]
```

DMファイル、DMディレクトリ、または本ツールで生成したGeoPackageを入力できます。
引数、オプション、終了コードは`dm-converter convert --help`を参照してください。

### MapLibreプレビュー

```bash
npm install --global ./dm-preview
dm-preview preview OUTPUT [--no-open]
dm-preview preview OUTPUT --distribution DIR [--no-open]
dm-preview bundle PMTILES OUTPUT
```

Node.jsパッケージがMapLibre出力ディレクトリをローカルHTTPサーバーで公開し、
同梱のStyle・sprite・glyphとあわせて配信します。通常はブラウザを自動的に開きます。
`--no-open`を指定すると、ブラウザを開かずURLだけを表示します。
GeoPackageを含むMapLibre出力を指定した場合は、既定で`OUTPUT/public`を配布用ディレクトリ
として使用します。別の場所へ出力する場合は`--distribution DIR`を指定します。
`bundle`はPMTiles、`style.json`、sprite、glyphを配布用フォルダにまとめます。詳細は
[dm-preview README](dm-preview/README.md)を参照してください。

## ラスタ PMTiles の試作

ラスタ出力のビルドには Rust 1.100 以降が必要です。

```bash
cd dm-converter
cargo build --release -p dm-rasterize
./target/release/dm-rasterize /path/to/dm.pmtiles /path/to/public/style.json /path/to/raster.pmtiles

dm-preview compare /path/to/vector-output /path/to/raster.pmtiles
```

Style の sprite・glyph への相対パスは Style ファイルの場所を基準に解決します。
比較画面は左右とも読み取り専用です。
描画は既定で最大4ワーカーを使います。メモリ使用量を抑える場合は `--workers 2` のように指定できます。

静岡市のような実データで描画性能を比較する場合は、変更前後の release バイナリを
用意し、同じズーム・座標で次のコマンドを実行します。Linux または WSL の
GNU time と、`dm-preview` の Node.js 依存が必要です。

```bash
node dm-preview/scripts/benchmark-rasterize.mjs input.pmtiles public/style.json 17 115921 51927 ./before ./after
```

指定座標を中心に最大9枚の MVT タイルを抽出し、各バイナリを交互に3回実行します。
座標の後に `--radius 2` を指定すると最大25枚、`--radius 0` では中心の1枚で比較できます。
実行時間、最大 RSS、描画器の初期化・資材処理・描画などの内訳を記録し、PMTiles の
SHA-256 が一致することを確認します。出力は一時ディレクトリに作成します。

Linux または WSL で呼び出しスタックを調べる場合は、デバッグ情報付きの release
バイナリと `perf` を使います。この実行時間は速度比較に含めません。

```bash
cargo build --manifest-path dm-converter/Cargo.toml --locked --release -p dm-rasterize --config 'profile.release.debug=1'
node dm-preview/scripts/benchmark-rasterize.mjs input.pmtiles public/style.json 17 115921 51927 \
  --radius 2 --profile rasterize.perf.data dm-converter/target/release/dm-rasterize
perf report --stdio -i rasterize.perf.data
```

`perf` の実行ファイルが PATH 上にない場合は `PERF` にパスを指定できます。
WSL で `perf record` を使えない場合は、同じ入力で `--callgrind` を指定できます。
Callgrind の命令数は、通常実行の経過時間と分けて扱います。

```bash
node dm-preview/scripts/benchmark-rasterize.mjs input.pmtiles public/style.json 17 115921 51927 \
  --callgrind rasterize.callgrind dm-converter/target/release/dm-rasterize
callgrind_annotate rasterize.callgrind
```

## テストとカバレッジ

各アプリのテストとカバレッジは、アプリのディレクトリから実行します。
ラスタ出力を含む Rust ワークスペース全体のテストには Rust 1.100 以降が必要です。

```bash
cd dm-converter
cargo test --workspace
cargo llvm-cov --workspace --all-features --html

cd ../dm-preview
npm install
npm test
npm run coverage
```

`dm-preview`のHTMLレポートは`dm-preview/coverage/index.html`に生成されます。
カバレッジの導入手順と出力形式の詳細は、各アプリのREADMEを参照してください。

### 詳細資料

- [MapLibre出力とプレビュー](docs/maplibre-preview.md)
- [dm-converter変換・出力仕様](dm-converter/docs/conversion-specification.md)
- [開発者向けドキュメント](docs/developer/README.md)

## ライセンス

dm-toolsはApache License, Version 2.0でライセンスされています。詳細は
[LICENSE](LICENSE)を参照してください。

第三者ソフトウェアおよび同梱アセットには、それぞれのライセンスが適用されます。
詳細は次を参照してください。

- [第三者ライセンス](dm-converter/docs/third-party-licenses.md)
- [dm-preview第三者ライセンス](dm-preview/THIRD_PARTY_LICENSES)
