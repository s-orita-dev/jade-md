// 公開用のリポジトリへ出す前の検査と、公開用のコミットを作る道具。
//   開発のリポジトリ（非公開）は履歴ごとは出さない。決めたコミットの中身だけを持つコミットを、公開用に作る
//   （2026-12-06 ユーザーの決定。履歴には、作者のメールアドレスと、消した後の物が残っているため）。
//
// 使い方:
//   node tools/public-export.mjs check [--ref <コミット>]
//       作業ツリーのファイル（--ref を渡せば、そのコミットのファイル）に、外に出せない物が無いかを調べる。
//       あれば場所を出して、終了コード 1。関門 ① が回す（tools\gate.ps1）。
//   node tools/public-export.mjs commit --name <作者の名前> --email <作者のメールアドレス> --message <コミットの文>
//                                       [--ref <コミット>] [--parent <公開側の前のコミット>] [--no-local-words]
//       先にそのコミット（既定は HEAD）の check を通し、同じ木（中身）を持つ新しいコミットを、このリポジトリの中に作る。
//       親は付けない（最初の公開）。2 回目からは、公開用のリポジトリの先頭を取ってきて --parent に渡す
//       （git fetch <公開用の URL> main の後の FETCH_HEAD）。このリポジトリのブランチやタグから届くコミットは、
//       親にできない（開発側のコミットが、一緒に公開されるため）。
//       取ってくるときは、必ず URL で取る。名前つきの remote（git remote add）で取ると、取ってきた先の印が付いて、
//       親にできなくなる。FETCH_HEAD は作業ツリーごとなので、取ってくる所と、この道具を回す所を同じにする。
//       見分けられない物: どの印からも届かず、作者が例のメールアドレスで、文に外に出せない物が無いコミットは、
//       開発側の物でも親にできてしまう。親には、必ず上の FETCH_HEAD を渡す。
//       作ったコミットの日時は、作った時の時刻と、この PC の時差になる。
//       ブランチ・索引・作業ツリーには触らず、フォルダへも書き出さない。プッシュもしない。
//       作ったコミットの番号を出すので、人が確かめてから、公開用のリポジトリへ送る
//       （git push <公開用の URL> <番号>:refs/heads/main）。送られるのは、そのコミットからたどれる物だけ。
//       この PC の一覧（下）が空のままでは止まる。一覧に書く物が本当に無いときだけ、--no-local-words を付ける。
//
//   前は、公開用のリポジトリの作業ツリーの中身を消してから書き出していた。消す先の守りに、レビューで 3 回続けて
//   穴が見つかったので、消す操作そのものをやめた（2026-12-06）。
//
// 調べる物（ファイルの中身と、ファイル・フォルダの名前）:
//   - メールアドレス。例の物（example.com・*.example など。下の ALLOWED_EMAIL）のほかは、すべて止める。
//     2026-12-06 に、文書（docs/implementation-plan.md）に個人のメールアドレスが残っているのを、レビューで見つけた。
//   - 内向きの IPv4 アドレス（10.x・172.16〜31.x・192.168.x・169.254.x・100.64〜127.x）。例には 192.0.2.x（文書用の範囲）を使う。
//     外向きのアドレスと、[at] のように書き換えたメールアドレスは見ない（出せない物は、下の一覧に書く）。
//   - ユーザー名入りのパス（C:\Users\ の後ろ、/home/ と /Users/ の後ろ）。例の名前（下の EXAMPLE_USERS）のほかは止める。
//     2026-12-06 に、テストの見本と測った結果の中に、この PC のユーザー名が残っているのを、レビューで見つけた。
//   - この PC だけに置く言葉の一覧（.git の info の中の public-export-words.txt。1 行に 1 つ。# で始まる行は飛ばす）。
//     アカウント名・サーバー名など、リポジトリに書けない値は、ここに書いて調べる。
//     .git の中に置くので、Git には入らず、どの作業ツリーからも同じ一覧を読む。
//   値そのものは出さない（場所と、伏せた形だけを出す。名前に値のあるファイルは、名前も伏せる）。
//
// この道具とそのテストも調べる（見つける物の見本は、テストの中で文字をつないで作る）。
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');

// 調べない場所: よそから写した物（それぞれのライセンスの文に、作者のメールアドレスがある）と、機械が作る一覧
const SKIP = [/^vendor\//, /^Cargo\.lock$/, /^apps\/jade-gpui\/assets\/webview\//];
// 文字として読まない拡張子（名前は調べる）
const BINARY = /\.(png|jpg|jpeg|gif|bmp|webp|ico|pdf|ttf|woff2?|node|exe|dll|zip)$/i;

// 例として使ってよいメールアドレス
const ALLOWED_EMAIL = [
    /@([a-z0-9-]+\.)*example\.(com|org|net|co\.jp)$/i,
    /@([a-z0-9-]+\.)*example$/i,
    /@users\.noreply\.github\.com$/i,
    /^noreply@anthropic\.com$/i,
    // テストの見本（apps/jade-gpui/src/href.rs の mailto の例）
    /^a@b\.jp$/i,
    // tools/dist/package-lock.json に入る、npm の glob 7 の廃止の知らせ（第三者の作者の連絡先。こちらで書いた物ではない）
    /^i@izs\.me$/i,
];
// @ の後ろの最後の区切りは英字だけ（色の書き方 ffffff@0.55 を拾わないため）。@ は、URL の中の書き方（%40）も見る
const EMAIL = /([A-Za-z0-9._%+-]+?)(?:@|%40)((?:[A-Za-z0-9-]+\.)+[A-Za-z]{2,})/g;
// 内向きの範囲（10.x・172.16〜31.x・192.168.x）と、リンクローカル（169.254.x）・共有（100.64〜127.x）。
// 外向きのアドレスは見ない（出せない物は、この PC の一覧に書く）。
// 後ろは「数字」と「. の後ろの数字」だけを除く（文の終わりの「.」の前のアドレスを拾うため。10.0.26100.0 は拾わない）
const PRIVATE_IP =
    /(?<![0-9.])(?:10\.\d{1,3}|192\.168|169\.254|172\.(?:1[6-9]|2\d|3[01])|100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7]))\.\d{1,3}\.\d{1,3}(?![0-9])(?!\.[0-9])/g;
// ユーザー名入りのパス。同じ所に 2 つの形が当たることがあるので、1 行の中の同じ当たりは 1 つにまとめる
const USER_NAME = '([^\\\\/\\s"\'`<>|:*?]+)';
const USER_PATHS = [
    // \ の形（JSON の中の \\ も。\\wsl$\…\home\ の形も）。大文字・小文字を区別しない
    new RegExp(`\\\\{1,2}(?:Users|home)\\\\{1,2}${USER_NAME}`, 'gi'),
    // ドライブの字（c: など）の後ろ。区切りは \ でも / でも、混ざっていてもよい。大文字・小文字を区別しない
    // 英数字のすぐ後ろの 1 字は、ドライブの字ではない（GET:/users/42 の T を拾っていた）
    new RegExp(`(?<![A-Za-z0-9])[A-Za-z]:[\\\\/]+users[\\\\/]+${USER_NAME}`, 'gi'),
    // / の形。Users と home の字のとおりだけ（区別しないと、URL の道の例 /users/42 まで拾う）。
    // 英数字のすぐ後ろの物（URL の途中）は拾わない。: の後ろ（scp の host: の形）は拾う
    new RegExp(`(?<![A-Za-z0-9._-])/(?:Users|home)/${USER_NAME}`, 'g'),
    // Git Bash（/c/ の後ろ）と WSL（/mnt/c/ の後ろ）の形。この作業は Git Bash から行うので、記録や文書に入りやすい。
    // Git Bash の形は、Users の字のとおりだけ（区別しないと、1 字のフォルダの下の users まで拾う）
    new RegExp(`(?<![A-Za-z0-9._-])/[A-Za-z]/Users/${USER_NAME}`, 'g'),
    new RegExp(`(?<![A-Za-z0-9._-])/mnt/[A-Za-z]/users/${USER_NAME}`, 'gi'),
    // ssh などの URL の中（ホストの名前のすぐ後ろなので、上の / の形では拾えない）
    new RegExp(`(?:ssh|sftp|rsync)://[^/\\s]+/(?:Users|home)/${USER_NAME}`, 'gi'),
];
// 例として使ってよいユーザー名（小文字で比べる）と、人の名前でない物
// （all は C:\Users\All Users、runner は CI の機械、ubuntu は借りた機械の既定の名前）。
// %USERNAME% や $env:USERNAME、{user} のような置き場所の印も通す
const EXAMPLE_USERS = new Set(['a', 'u', '名前', 'taro', 'someone', 'user', 'username', 'public', 'default', 'all', 'runner', 'ubuntu']);
const PLACEHOLDER_USER = /^[%${[(]/;

const HINT =
    '直し方: 例の値に替えてください（メールアドレスは example.com、IP アドレスは 192.0.2.x、ユーザー名は taro か 名前）。' +
    '本当に例の値なら、tools/public-export.mjs の ALLOWED_EMAIL か EXAMPLE_USERS に足してください';

/** 値を伏せる（頭の 1 文字と長さだけを残す） */
export function mask(value) {
    return value.length <= 2 ? '*'.repeat(value.length) : `${value[0]}${'*'.repeat(value.length - 1)}`;
}

/** 1 つのファイルの文（または 1 つの名前）から、外に出せない物を探す。返すのは { line, kind, shown } の並び */
export function findingsOfText(text, localWords = []) {
    const out = [];
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        for (const m of line.matchAll(EMAIL)) {
            if (ALLOWED_EMAIL.some((re) => re.test(`${m[1]}@${m[2]}`))) continue;
            out.push({ line: i + 1, kind: 'メールアドレス', shown: `${mask(m[1])}@${m[2]}` });
        }
        for (const m of line.matchAll(PRIVATE_IP)) {
            out.push({ line: i + 1, kind: '内向きの IP アドレス', shown: m[0].replace(/\d+\.\d+$/, '*.*') });
        }
        const users = new Set();
        for (const re of USER_PATHS) {
            for (const m of line.matchAll(re)) {
                if (EXAMPLE_USERS.has(m[1].toLowerCase()) || PLACEHOLDER_USER.test(m[1]) || users.has(m[1])) continue;
                users.add(m[1]);
                out.push({ line: i + 1, kind: 'ユーザー名入りのパス', shown: mask(m[1]) });
            }
        }
        const lower = line.toLowerCase();
        for (const word of localWords) {
            if (lower.includes(word.toLowerCase())) out.push({ line: i + 1, kind: 'この PC の一覧の言葉', shown: mask(word) });
        }
    }
    return out;
}

/** この PC だけに置く言葉の一覧を読む（無ければ空） */
export function readLocalWords(file) {
    if (!existsSync(file)) return [];
    return readFileSync(file, 'utf8')
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter((s) => s && !s.startsWith('#'));
}

/**
 * git を呼ぶ。失敗したときのエラーの文には、何の操作かと終了コードだけを入れる
 * （Node の元の文にはコマンドの引数がそのまま入り、git の文には渡した言葉が入りうるので、どちらも出さない）。
 */
function git(repo, args, options = {}) {
    try {
        return execFileSync('git', ['-C', repo, ...args], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, stdio: ['pipe', 'pipe', 'pipe'], ...options });
    } catch (e) {
        const name = args.find((a) => !a.startsWith('-')) ?? 'git';
        const err = new Error(`git の ${name} が失敗しました（終了コード ${e.status ?? '無し'}。場所: ${repo}）`);
        err.status = e.status;
        throw err;
    }
}

/** この PC だけに置く言葉の一覧の場所。.git（作業ツリーが違っても同じ本体）の中なので、Git に入らず、どの作業ツリーから見ても同じ */
export function localWordsFile(repo) {
    const common = realpathSync.native(resolve(repo, git(repo, ['rev-parse', '--git-common-dir']).trim()));
    return join(common, 'info', 'public-export-words.txt');
}

/** そのコミット（ref が null なら作業ツリー。まだ追跡していない物も、無視している物は除く）のファイルの名前 */
function listFiles(repo, ref) {
    const raw = ref ? git(repo, ['ls-tree', '-r', '-z', '--name-only', ref]) : git(repo, ['ls-files', '-z', '--cached', '--others', '--exclude-standard']);
    return raw.split('\0').filter(Boolean);
}

/**
 * ファイルの名前の、出すための形。名前に外に出せない物が無ければ、そのまま。
 * あれば、当たった区切り（フォルダかファイルの名前）を伏せる。それでも残る（区切りをまたいで当たる）なら、全部を伏せる。
 */
function displayName(file, localWords) {
    if (!findingsOfText(file, localWords).length) return file;
    const masked = file
        .split('/')
        .map((part) => (findingsOfText(part, localWords).length ? mask(part) : part))
        .join('/');
    return findingsOfText(masked, localWords).length ? mask(file) : masked;
}

/**
 * そのコミット（ref が null なら作業ツリー）のファイルを調べる。
 * 返すのは { file, line, kind, shown, place } の並び。名前で当たった物は line が 0。
 * file は元の名前（値が入っていることがある）。人に見せるときは、place（伏せた形）を使う。
 */
export function check(repo, ref, localWords = []) {
    // ファイルごとに git show を呼ぶと遅い（約 1,000 ファイル）ので、当たりそうな行だけを git grep で拾い、下で確かめる
    const patterns = ['[A-Za-z0-9._%+-]+(@|%40)[A-Za-z0-9-]+\\.[A-Za-z0-9.-]+', '[0-9]+\\.[0-9]+\\.[0-9]+\\.[0-9]+', '([Uu][Ss][Ee][Rr][Ss]|[Hh][Oo][Mm][Ee])[\\/]'];
    const candidates = [...grepLines(repo, ref, ['-E'], patterns)];
    if (localWords.length) candidates.push(...grepLines(repo, ref, ['-F', '-i'], localWords));
    const seen = new Set();
    const places = new Map();
    const out = [];
    const add = (file, line, text) => {
        for (const f of findingsOfText(text, localWords)) {
            const key = `${file}:${line}:${f.kind}:${f.shown}`;
            if (seen.has(key)) continue;
            seen.add(key);
            if (!places.has(file)) places.set(file, displayName(file, localWords));
            out.push({ file, line, kind: f.kind, shown: f.shown, place: places.get(file) });
        }
    };
    for (const file of listFiles(repo, ref)) {
        if (!SKIP.some((re) => re.test(file))) add(file, 0, file);
    }
    for (const { file, line, text } of candidates) {
        if (SKIP.some((re) => re.test(file)) || BINARY.test(file)) continue;
        add(file, line, text);
    }
    return out;
}

/** git grep の当たった行（{ file, line, text }）。1 件も無ければ空 */
function grepLines(repo, ref, flags, patterns) {
    let raw;
    try {
        // 探す言葉は、コマンドの引数に載せず、標準入力で渡す（-f -。引数は、ほかのプロセスから見えるため）。
        // コミットを渡さなければ、作業ツリーのファイル（まだ追跡していない物も。無視している物は除く）を調べる
        raw = git(repo, ['grep', '-n', '-I', '--null', ...flags, '-f', '-', ...(ref ? [ref] : ['--untracked'])], { input: `${patterns.join('\n')}\n` });
    } catch (e) {
        if (e.status === 1) return []; // 1 件も当たらない
        throw e;
    }
    const out = [];
    for (const row of raw.split('\n')) {
        // <コミット>:<ファイル>\0<行>\0<文>
        const [head, line, ...rest] = row.split('\0');
        if (!line) continue;
        out.push({ file: ref ? head.slice(head.indexOf(':') + 1) : head, line: Number(line), text: rest.join('\0') });
    }
    return out;
}

/** 当たった物を、値を出さない 1 行にまとめる */
const summary = (found) => found.map((f) => `${f.kind} ${f.shown}`).join('、');

/** 2 つのコミットが、同じ履歴につながっているか（共通の先祖があるか） */
function sharesHistory(repo, a, b) {
    try {
        return git(repo, ['merge-base', a, b]).trim() !== '';
    } catch (e) {
        if (e.status === 1) return false; // 共通の先祖が無い
        throw e;
    }
}

/**
 * そのコミットと同じ木（中身）を持つ、公開用のコミットを、このリポジトリの中に作る。返すのは、作ったコミットの番号。
 * 親は、渡さなければ付けない（最初の公開）。渡すなら、公開側の前のコミット。
 * ブランチ・索引・作業ツリーには触らず、何も消さない。元の履歴は、作ったコミットからたどれない。
 */
export function makeCommit(repo, ref, { name, email, message, parent = null, localWords = [] }) {
    if (!name?.trim() || !email?.trim() || !message?.trim()) throw new Error('作者の名前とメールアドレス、コミットの文が要ります');
    // 作者は、公開の履歴に残る。メールアドレスは、全体が 1 つのアドレスで、例の物（GitHub の noreply など）のときだけ通す
    // （例の物の式は終わりだけを見るので、前に別のアドレスを付けた形が通っていた）
    if (!/^[^\s<>@]+@[^\s<>@]+$/.test(email) || !ALLOWED_EMAIL.some((re) => re.test(email))) {
        throw new Error('作者のメールアドレスが、例の物（GitHub の noreply など）ではありません。公開の履歴に残るので、noreply の物を渡してください');
    }
    const bad = findingsOfText(`${name}\n${message}`, localWords);
    if (bad.length) throw new Error(`作者の名前かコミットの文に、外に出せない物があります（${summary(bad)}）`);

    const tree = git(repo, ['rev-parse', '--verify', `${ref}^{tree}`]).trim();
    const args = ['commit-tree', tree];
    if (parent) {
        const parentSha = git(repo, ['rev-parse', '--verify', `${parent}^{commit}`]).trim();
        // 親に元の履歴のコミットを渡すと、プッシュで元の履歴ごと公開される。公開側の履歴は、元の履歴とつながらないはず
        if (sharesHistory(repo, parentSha, ref)) {
            throw new Error('親に渡したコミットが、元の履歴につながっています。親には、公開用のリポジトリから取ってきた先頭を渡してください');
        }
        // 元の履歴とつながらない開発側のコミット（別の根のブランチなど）も、親にすると一緒に公開される。
        // 公開用のリポジトリから取ってきた先頭（FETCH_HEAD）は、このリポジトリのどの印からも届かない
        if (git(repo, ['for-each-ref', '--contains', parentSha, '--format=%(refname)']).trim()) {
            throw new Error(
                '親に渡したコミットが、このリポジトリのブランチかタグ（取ってきた先の印も）から届きます。' +
                    '親には、公開用のリポジトリから取ってきた先頭（git fetch <URL> main の後の FETCH_HEAD）を渡してください',
            );
        }
        const emails = new Set(git(repo, ['log', '--format=%ae%n%ce', parentSha]).split('\n').filter(Boolean));
        if ([...emails].some((e) => !ALLOWED_EMAIL.some((re) => re.test(e)))) {
            throw new Error('親の履歴に、例の物でないメールアドレスの作者がいます。親には、公開用のリポジトリから取ってきた先頭を渡してください');
        }
        const inHistory = findingsOfText(git(repo, ['log', '--format=%an%n%cn%n%B', parentSha]), localWords);
        if (inHistory.length) {
            const kinds = [...new Set(inHistory.map((f) => `${f.kind} ${f.shown}`))].join('、');
            throw new Error(`親の履歴の作者の名前かコミットの文に、外に出せない物があります（${kinds}）。親には、公開用のリポジトリから取ってきた先頭を渡してください`);
        }
        args.push('-p', parentSha);
    }
    const env = { ...process.env, GIT_AUTHOR_NAME: name, GIT_AUTHOR_EMAIL: email, GIT_COMMITTER_NAME: name, GIT_COMMITTER_EMAIL: email };
    const sha = git(repo, args, { env, input: message.endsWith('\n') ? message : `${message}\n` }).trim();
    if (git(repo, ['rev-parse', `${sha}^{tree}`]).trim() !== tree) throw new Error('作ったコミットの木が、元のコミットと違います');
    return sha;
}

/** コマンドの本体。repo は元のリポジトリ（既定は、この道具のあるリポジトリ）。返すのは終了コード */
export function main(argv, repo = root) {
    const argOf = (name) => (argv.includes(name) ? argv[argv.indexOf(name) + 1] : undefined);
    const command = argv[0];
    const refArg = argOf('--ref');
    const author = { name: argOf('--name'), email: argOf('--email'), message: argOf('--message') };
    if ((command !== 'check' && command !== 'commit') || (command === 'commit' && !(author.name && author.email && author.message))) {
        console.error('使い方: node tools/public-export.mjs check [--ref <コミット>]');
        console.error('        node tools/public-export.mjs commit --name <名前> --email <メールアドレス> --message <文> [--ref <コミット>] [--parent <コミット>] [--no-local-words]');
        return 2;
    }
    const wordsFile = localWordsFile(repo);
    const words = readLocalWords(wordsFile);
    if (command === 'commit' && !words.length && !argv.includes('--no-local-words')) {
        console.error(`この PC の一覧が空です: ${wordsFile}`);
        console.error('リポジトリに書けない値（アカウント名・サーバー名など）を 1 行に 1 つ書いてから、もう一度回してください。書く物が無ければ --no-local-words を付けます');
        return 2;
    }
    // check は、コミットを渡さなければ作業ツリーを調べる（関門 ① がコミットの前に回す）。commit は必ずコミットから作る
    const sha = command === 'commit' || refArg ? git(repo, ['rev-parse', '--verify', `${refArg ?? 'HEAD'}^{commit}`]).trim() : null;
    const found = check(repo, sha, words);
    for (const f of found) console.log(`${f.place}${f.line ? `:${f.line}` : '（名前）'}\t${f.kind}\t${f.shown}`);
    const what = sha ? `コミット ${sha.slice(0, 8)}` : '作業ツリー';
    console.log(`調べた物: ${what}。外に出せない物: ${found.length} 件（この PC の一覧の言葉 ${words.length} 個）`);
    if (found.length) {
        console.log(HINT);
        return 1;
    }
    if (command === 'check') return 0;

    const parent = argOf('--parent');
    let made;
    try {
        made = makeCommit(repo, sha, { ...author, parent, localWords: words });
    } catch (e) {
        console.error(e.message);
        return 1;
    }
    console.log(`公開用のコミットを作りました: ${made}`);
    console.log(`  中身: ${what} と同じ木。親: ${parent ? parent : '無し（最初の公開）'}。作者: ${author.name} <${author.email}>`);
    console.log('プッシュはしていません。git show --stat で確かめてから、公開用のリポジトリへ送ります:');
    console.log(`  git push <公開用のリポジトリの URL> ${made}:refs/heads/main`);
    return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    try {
        process.exitCode = main(process.argv.slice(2));
    } catch (e) {
        console.error(e.message);
        process.exitCode = 1;
    }
}
