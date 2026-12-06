# vendor/resvg（resvg 0.45.1 の写し）

crates.io の resvg 0.45.1 を写し、下の変更を入れたもの。ルートの Cargo.toml の [patch.crates-io] で、jade-gpui と
vendor/gpui の両方がこれを使う（`cargo tree -i resvg` で resvg は 1 つだけ）。

- 写した元: crates.io の `resvg` 0.45.1（Cargo.lock の checksum `a8928798c0a55e03c9ca6c4c6846f76377427d2c1e1f7e6de3c06ae57942df43`）
- ライセンス: `Cargo.toml` の `license = "Apache-2.0 OR MIT"`。元の `LICENSE-APACHE`・`LICENSE-MIT` をそのまま置いた。
  どちらも、変えたファイルの公開を求めない種類（変えたことを示し、ライセンスの文を残せばよい）
- 写した物: `Cargo.toml`・`LICENSE-APACHE`・`LICENSE-MIT`・`README.md`・`src/`・`examples/`（`Cargo.toml` の [[example]] が
  参照するので置いた。中身は変えていない）。写していないもの: `Cargo.lock`・`Cargo.toml.orig`（crates.io の包みに tests は無い）
- usvg・tiny-skia は写さない。Cargo.lock の版は usvg 0.45.1・tiny-skia 0.11.4 で、resvg 0.45.1 の `Cargo.toml` が求める版
  （usvg 0.45.1・tiny-skia 0.11.4）と同じ

## 元との差

元との差は、次の 2 つのファイルだけ（ほかのファイルは、crates.io の物と同じ）。

| ファイル | 行 | 変更 | 理由 |
|---|---|---|---|
| `src/lib.rs` | 52〜72 行（元の `render`（34〜50 行）と `render_node` の説明の間） | `pub fn render_node_at(node, transform, pixmap)` を足した。中は `render` と同じく描く先の大きさから `max_bbox` を求め、`render::render_node(node, &ctx, transform, pixmap)` を呼ぶだけ | 画像のタブ・拡大表示の SVG を、描く先に掛からない物を飛ばして速く描く（apps/jade-gpui の `editor/svg_tiles.rs` の `render_culled`。R147）。元からある `render_node` は、渡した変換に描く範囲の左上（-bbox）を足してから描くので、前もって +bbox を足しても、足して引く丸めで変換の最後の桁がずれ、組の入れ物の範囲（整数に切る）が 1 画素ずれて、`resvg::render` と画素が違った（無作為の図 2 万通りのうち 33 通り、最大 47 画素・色の差 79）。ちょうど同じ変換を作れない値も多かった。描く範囲の無い物（幅か高さが 0 の線）も描けなかった。`render_node_at` は、`resvg::render`（`render::render_nodes`）が物ごとに呼ぶのと同じ関数を、同じ変換で呼ぶので、画素が同じになる |
| `Cargo.toml` | 末尾（113〜118 行） | `[lints.rust]` で `deprecated`・`mismatched_lifetime_syntaxes`・`unstable_name_collisions` を出さない | 新しい rustc で、元のコードに警告が 6 つ出る（依存の rgb の古い trait、標準に同じ名前が入りうる関数、寿命の書き方）。関門 ① の clippy は、workspace の外の path の依存の警告も数えて、0 を求める。コードの中身は変えない |

## 版を上げるとき

新しい版を写し直し、上の変更をもう一度入れる。apps/jade-gpui の Cargo.toml は resvg を `=0.45.1` で固定している。
上げた後は、`editor/svg_tiles.rs` の単体テスト `same_as_whole_render_*`（前の描き方、つまり帯ごとの `resvg::render` と、
画素で比べる。許しは 0 画素。関門 ① に入っている）が、描き方のずれを止める。usvg・tiny-skia だけを上げるときも同じ。
