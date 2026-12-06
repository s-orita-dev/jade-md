// jade-napi の型（src/lib.rs と合わせて手で書いている。API を変えたら両方を直す）

/** メモ（Electron 版 Jade のメモと同じ形） */
export interface Memo {
  /** 仮想パス（ルート名/サブフォルダ/タイトル.md） */
  file: string;
  /** 入っているフォルダの仮想パス */
  folder: string;
  title: string;
  /** 本文（frontmatter を除く。LF） */
  body: string;
  /** frontmatter の項目。'#raw' に元の文字（frontmatter が無ければ '#raw' は無い） */
  meta: Record<string, string>;
  /** 更新日時（ミリ秒。fs.Stats の mtimeMs と同じ） */
  updated: number;
  /** UTF-8 として読めない部分があったか */
  broken: boolean;
}

export interface ScanError {
  path: string;
  message: string;
}

export interface ScanResult {
  /** 読んだメモ（仮想パスの順） */
  memos: Memo[];
  /** フォルダの仮想パス（ルート自身は含めない。名前順） */
  dirs: string[];
  /** 読めなかったフォルダ・ファイル */
  errors: ScanError[];
}

/**
 * ルートをたどり、メモを読む（スレッドプールで動く）。
 * @param rootName 仮想パスの先頭（/ を含まない）
 * @param ignore 設定の「除外するもの」（省略時は node_modules）
 */
export function scanRoot(dir: string, rootName: string, ignore?: string | null): Promise<ScanResult>;

export interface QueryError {
  text: string;
  detail: string;
}

export interface SearchResult {
  /** 一致したメモの仮想パス（仮想パスの順） */
  files: string[];
  /** 条件にできなかった語（誤った正規表現など） */
  errors: QueryError[];
}

export interface Backlink {
  /** リンクしているメモの仮想パス */
  file: string;
  /** リンクのある行の先頭（本文の UTF-16 の位置＝JavaScript の文字列の添字） */
  lineStarts: number[];
}

export interface TagSummary {
  tag: string;
  /** そのタグが付いたメモの数 */
  memos: number;
  /** 書いた回数の合計 */
  uses: number;
}

/** 読み込んだメモの集まり */
export class Vault {
  constructor(memos: Memo[]);
  /** メモの数 */
  readonly size: number;
  /** サイドバーの検索と同じ書き方で探す */
  search(query: string): SearchResult;
  /** file のメモへのバックリンク（メモが無ければ空） */
  backlinks(file: string): Backlink[];
  /** リンク先のメモの仮想パス（見つからなければ null） */
  resolveWiki(target: string, fromFolder: string): string | null;
  /** メモのタグ（メモが無ければ空） */
  tagsOf(file: string): string[];
  /** 全メモのタグの集計（メモの数の多い順、同数なら名前順） */
  tagSummary(): TagSummary[];
}
