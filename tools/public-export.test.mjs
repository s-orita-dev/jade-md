// tools/public-export.mjs（公開用のリポジトリへ出す前の検査と、公開用のコミットを作る道具）のテスト。
// 一時フォルダに小さい Git のリポジトリを作って確かめる。終わりに消す（tools\temp-leak-check.mjs）。
// 見つける物の見本は、文字をつないで作る（このファイル自身も検査を通るように。丸ごと除外すると、本物の値を貼っても通ってしまう）。
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import * as tool from './public-export.mjs';

const { check, findingsOfText, mask, readLocalWords } = tool;

// 見本の値（つないで作る）
const MAIL = ['taro.yamada', 'gmail.com'].join('@');
const MAIL2 = ['hanako.sato', 'gmail.com'].join('@');
const ip = (...parts) => parts.join('.');
const userPath = (name) => ['C:', 'Users', name, 'Documents'].join('\\');

const made = [];
after(() => {
    for (const dir of made) rmSync(dir, { recursive: true, force: true });
});

function git(repo, ...args) {
    return execFileSync('git', ['-C', repo, ...args], { encoding: 'utf8' });
}

function tempDir() {
    const dir = mkdtempSync(join(tmpdir(), 'jade-public-export-test-'));
    made.push(dir);
    return dir;
}

/** 一時フォルダに、渡したファイルを 1 コミットにしたリポジトリを作る（at を渡せば、その場所に作る） */
function repoWith(files, at = tempDir()) {
    mkdirSync(at, { recursive: true });
    git(at, 'init', '-q');
    git(at, 'config', 'user.name', 'test');
    git(at, 'config', 'user.email', 'test@example.com');
    git(at, 'config', 'core.autocrlf', 'false');
    for (const [name, text] of Object.entries(files)) {
        mkdirSync(dirname(join(at, name)), { recursive: true });
        writeFileSync(join(at, name), text);
    }
    git(at, 'add', '-A');
    git(at, 'commit', '-q', '-m', 'test');
    return at;
}

/** console の出力を集めて fn を呼ぶ。返すのは { code, text } */
function captured(fn) {
    const lines = [];
    const log = console.log;
    const error = console.error;
    console.log = (...a) => lines.push(a.join(' '));
    console.error = (...a) => lines.push(a.join(' '));
    try {
        return { code: fn(), text: lines.join('\n') };
    } finally {
        console.log = log;
        console.error = error;
    }
}

test('個人のメールアドレスを見つけ、値は伏せて出す', () => {
    const found = findingsOfText(`a\n  git config --local user.email ${MAIL}\n`);
    assert.deepEqual(found, [{ line: 2, kind: 'メールアドレス', shown: 't**********@gmail.com' }]);
});

test('例のメールアドレス（example の下の名前も）と、色の書き方（ffffff@0.55）は拾わない', () => {
    const text = [
        'mailto:taro@example.com',
        'x@example.co.jp y@c.example z@mail.d.example',
        'admin@db01.example.com ops@mail.example.org',
        'Co-Authored-By: Claude <noreply@anthropic.com>',
        '123+name@users.noreply.github.com',
        'mailto:a@b.jp',
        'ffffff@0.55 rgb@0.80',
    ].join('\n');
    assert.deepEqual(findingsOfText(text), []);
});

test('内向きの IP アドレスを見つけ（文の終わりの「.」の前でも）、文書用の範囲と版の番号は拾わない', () => {
    const text = [
        `\\\\${ip(192, 168, 10, 20)}\\share`,
        `${ip(10, 1, 2, 3)} と ${ip(172, 20, 0, 5)}`,
        `接続先は ${ip(10, 1, 2, 3)}.`,
        `（${ip(192, 168, 1, 10)}）。`,
        '192.0.2.1 と 10.0.19041 と 10.0.26100.0 と 1.10.2.3.4',
    ].join('\n');
    assert.deepEqual(
        findingsOfText(text).map((f) => [f.line, f.kind, f.shown]),
        [
            [1, '内向きの IP アドレス', '192.168.*.*'],
            [2, '内向きの IP アドレス', '10.1.*.*'],
            [2, '内向きの IP アドレス', '172.20.*.*'],
            [3, '内向きの IP アドレス', '10.1.*.*'],
            [4, '内向きの IP アドレス', '192.168.*.*'],
        ],
    );
});

test('ユーザー名入りのパスを見つけ、例の名前（名前・taro・a など）は拾わない', () => {
    const found = findingsOfText(
        [
            userPath('hanako'),
            userPath('hanako').replaceAll('\\', '\\\\'),
            ['', 'home', 'hanako', 'vault'].join('/'),
            userPath('名前'),
            userPath('taro').toLowerCase(),
            userPath('a'),
            'C:\\Users\\<名前>\\Documents と %USERPROFILE%\\Documents',
            '123+name@users.noreply.github.com',
        ].join('\n'),
    );
    assert.deepEqual(
        found.map((f) => [f.line, f.kind, f.shown]),
        [
            [1, 'ユーザー名入りのパス', 'h*****'],
            [2, 'ユーザー名入りのパス', 'h*****'],
            [3, 'ユーザー名入りのパス', 'h*****'],
        ],
    );
});

test('ユーザー名入りのパスは、小文字の / の形と、\\ の形の home の後ろも見つけ、機械の名前（runner・All Users）は拾わない', () => {
    const found = findingsOfText(
        [
            ['c:', 'users', 'hanako', 'vault'].join('/'),
            ['', '', 'wsl$', 'Ubuntu', 'home', 'hanako'].join('\\'),
            ['', 'home', 'runner', 'work'].join('/'),
            ['C:', 'Users', 'All Users', 'x'].join('\\'),
        ].join('\n'),
    );
    assert.deepEqual(
        found.map((f) => [f.line, f.kind, f.shown]),
        [
            [1, 'ユーザー名入りのパス', 'h*****'],
            [2, 'ユーザー名入りのパス', 'h*****'],
        ],
    );
});

test('@ を %40 と書いたメールアドレスと、リンクローカル・共有の範囲の IP アドレスも見つける', () => {
    const found = findingsOfText(
        [
            ['taro.yamada', 'gmail.com'].join('%40'),
            ip(169, 254, 3, 4),
            ip(100, 64, 0, 9),
            // 範囲の外と、例のアドレスは拾わない
            `${ip(100, 63, 0, 9)} ${ip(100, 128, 0, 1)} ${['taro', 'example.com'].join('%40')}`,
        ].join('\n'),
    );
    assert.deepEqual(
        found.map((f) => [f.line, f.kind, f.shown]),
        [
            [1, 'メールアドレス', 't**********@gmail.com'],
            [2, '内向きの IP アドレス', '169.254.*.*'],
            [3, '内向きの IP アドレス', '100.64.*.*'],
        ],
    );
});

test('この PC の一覧の言葉は、大文字・小文字を区別せずに見つけ、値は伏せて出す', () => {
    const found = findingsOfText('接続先は FileSrv01 です\n', ['filesrv01']);
    assert.deepEqual(found, [{ line: 1, kind: 'この PC の一覧の言葉', shown: 'f********' }]);
});

test('この PC の一覧は、空の行と # の行を飛ばす。ファイルが無ければ空', () => {
    const file = join(tempDir(), 'words.txt');
    assert.deepEqual(readLocalWords(file), []);
    writeFileSync(file, '# 説明\r\n\r\n  filesrv01  \r\nadmin-x\r\n');
    assert.deepEqual(readLocalWords(file), ['filesrv01', 'admin-x']);
});

test('この PC の一覧の置き場所は、どの作業ツリーから見ても同じ（.git の info の中）', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    const other = join(tempDir(), 'wt');
    git(repo, 'worktree', 'add', '-q', other, '-b', 'side');
    const fromMain = tool.localWordsFile(repo);
    assert.equal(tool.localWordsFile(other), fromMain);
    assert.equal(fromMain, join(realpathSync.native(repo), '.git', 'info', 'public-export-words.txt'));
});

test('伏せた形は、頭の 1 文字と長さだけを残す', () => {
    assert.equal(mask('abcdef'), 'a*****');
    assert.equal(mask('ab'), '**');
});

test('check は、コミットの中のファイルを調べ、場所を返す。よそから写した物とバイナリは調べない', () => {
    const repo = repoWith({
        'docs/plan.md': `1 行目\nuser.email ${MAIL}\n`,
        'src/日本語の名前.rs': `// ${ip(192, 168, 1, 5)} に置く\n`,
        'vendor/gpui/LICENSE': `${MAIL2}\n`,
        'Cargo.lock': `${MAIL2}\n`,
        'img/a.png': `${MAIL2}\n`,
        'ok.md': 'taro@example.com\n',
    });
    const found = check(repo, 'HEAD').map((f) => `${f.file}:${f.line}:${f.kind}`);
    assert.deepEqual(found.sort(), ['docs/plan.md:2:メールアドレス', 'src/日本語の名前.rs:1:内向きの IP アドレス']);
    assert.deepEqual(check(repo, 'HEAD', ['行目']).filter((f) => f.kind === 'この PC の一覧の言葉').length, 1);
});

test('check は、ファイルとフォルダの名前も調べる', () => {
    const repo = repoWith({ 'docs/FileSrv01 の手順.md': '本文\n', [`notes/${MAIL}.md`]: '本文\n' });
    const found = check(repo, 'HEAD', ['filesrv01']).map((f) => `${f.file}:${f.line}:${f.kind}`);
    assert.deepEqual(found.sort(), ['docs/FileSrv01 の手順.md:0:この PC の一覧の言葉', `notes/${MAIL}.md:0:メールアドレス`].sort());
});

test('check は、コミットを渡さなければ作業ツリーを調べる（まだ追跡していないファイルも。無視している物は除く）', () => {
    const repo = repoWith({ 'a.md': '本文\n', '.gitignore': 'ignored.txt\n' });
    assert.deepEqual(check(repo, null), []);
    writeFileSync(join(repo, 'a.md'), `本文\n${MAIL}\n`);
    writeFileSync(join(repo, 'new.md'), `${ip(10, 1, 2, 3)}\n`);
    writeFileSync(join(repo, 'ignored.txt'), `${MAIL2}\n`);
    const found = check(repo, null).map((f) => `${f.file}:${f.line}:${f.kind}`);
    assert.deepEqual(found.sort(), ['a.md:2:メールアドレス', 'new.md:1:内向きの IP アドレス']);
    // コミットを渡せば、コミットの中身だけを調べる
    assert.deepEqual(check(repo, 'HEAD'), []);
});

test('check は、何も無ければ空を返す', () => {
    const repo = repoWith({ 'a.md': '本文\n', 'b.rs': 'fn main() {}\n' });
    assert.deepEqual(check(repo, 'HEAD'), []);
});

test('git が失敗しても、エラーの文に、この PC の一覧の言葉と git のコマンドの中身を出さない', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    assert.throws(
        () => check(repo, 'no-such-ref', ['secretword']),
        // Node の元の文（Command failed: git … <引数の全部>）を、そのまま出さない
        (e) => !e.message.includes('secretword') && !e.message.includes('Command failed') && !e.message.includes('--null'),
    );
});

test('check は、名前で当たったファイルの場所も、当たった部分を伏せて出す', () => {
    const repo = repoWith({ 'docs/FileSrv01 の手順.md': '本文\n', [`notes/${MAIL}.md`]: '本文\n' });
    writeFileSync(tool.localWordsFile(repo), 'filesrv01\n');
    const r = captured(() => tool.main(['check', '--ref', 'HEAD'], repo));
    assert.equal(r.code, 1);
    assert.equal(r.text.includes(MAIL), false, 'メールアドレスが出ている');
    assert.equal(r.text.toLowerCase().includes('filesrv01'), false, '一覧の言葉が出ている');
    // どのフォルダの物かは分かる
    assert.match(r.text, /notes\//);
    assert.match(r.text, /docs\//);
});

test('check が落ちたときは、直し方を 1 行で出す', () => {
    const repo = repoWith({ 'a.md': `${MAIL}\n` });
    const r = captured(() => tool.main(['check', '--ref', 'HEAD'], repo));
    assert.equal(r.code, 1);
    assert.match(r.text, /example\.com/);
    assert.match(r.text, /192\.0\.2/);
    assert.equal(r.text.includes(MAIL), false);
});

test('check は、名前にも中身にも値があるファイルの場所を、どの行でも伏せて出す', () => {
    const repo = repoWith({ [`notes/${MAIL}.md`]: `${MAIL}\n`, 'docs/FileSrv01.md': 'FileSrv01 に置く\n' });
    writeFileSync(tool.localWordsFile(repo), 'filesrv01\n');
    const r = captured(() => tool.main(['check', '--ref', 'HEAD'], repo));
    assert.equal(r.code, 1);
    assert.equal(r.text.includes(MAIL), false, 'メールアドレスが出ている');
    assert.equal(r.text.toLowerCase().includes('filesrv01'), false, '一覧の言葉が出ている');
    // 中身の当たりは、行の番号つきで出る
    assert.match(r.text, /notes\/.*:1\t/);
    assert.match(r.text, /docs\/.*:1\t/);
});

test('check は、/ をまたぐ一覧の言葉が名前にあれば、名前を丸ごと伏せて出す', () => {
    const repo = repoWith({ [`alpha/beta/${MAIL}.md`]: '本文\n' });
    writeFileSync(tool.localWordsFile(repo), 'alpha/beta\n');
    const r = captured(() => tool.main(['check', '--ref', 'HEAD'], repo));
    assert.equal(r.code, 1);
    assert.equal(r.text.toLowerCase().includes('alpha/beta'), false, '一覧の言葉が出ている');
    assert.equal(r.text.includes(MAIL), false, 'メールアドレスが出ている');
});

test('URL の道の例（/users/42 など）と、機械の既定の名前（ubuntu）は、ユーザー名入りのパスとして拾わない', () => {
    const found = findingsOfText(
        [
            'GET /users/42 と GET /users/me',
            ['', 'home', 'ubuntu', 'app'].join('/'),
            // 拾う物: 頭が大文字の Users と、ドライブの字の付いた小文字の形
            ['', 'Users', 'hanako', 'x'].join('/'),
            ['d:', 'users', 'hanako'].join('/'),
        ].join('\n'),
    );
    assert.deepEqual(
        found.map((f) => [f.line, f.kind, f.shown]),
        [
            [3, 'ユーザー名入りのパス', 'h*****'],
            [4, 'ユーザー名入りのパス', 'h*****'],
        ],
    );
});

test('check は、この PC の一覧の言葉を、git の引数に載せない（GIT_TRACE に出ない）', () => {
    const repo = repoWith({ 'a.md': 'secretword-123 を含む\n' });
    const trace = join(tempDir(), 'trace.txt');
    const before = process.env.GIT_TRACE;
    process.env.GIT_TRACE = trace;
    try {
        assert.equal(check(repo, 'HEAD', ['secretword-123']).length, 1);
    } finally {
        if (before === undefined) delete process.env.GIT_TRACE;
        else process.env.GIT_TRACE = before;
    }
    const text = readFileSync(trace, 'utf8');
    assert.match(text, /grep/);
    assert.equal(text.includes('secretword-123'), false);
});

// ── 公開用のコミットを作る（書き出し先のフォルダを使わない。何も消さない）──
const AUTHOR = { name: 'jade-dev', email: '123+jade-dev@users.noreply.github.com' };

test('makeCommit は、決めたコミットと同じ木で、親の無いコミットを作る。元の履歴はたどれず、作者は渡した物になる', () => {
    const repo = repoWith({ 'a.md': '1 版\n', 'hooks/pre-commit': '#!/bin/sh\n' });
    git(repo, 'update-index', '--chmod=+x', '--', 'hooks/pre-commit');
    writeFileSync(join(repo, 'a.md'), '2 版\n');
    git(repo, 'commit', '-q', '-a', '-m', '2 版');
    const refsBefore = git(repo, 'for-each-ref');
    const headBefore = git(repo, 'rev-parse', 'HEAD').trim();
    const indexBefore = readFileSync(join(repo, '.git', 'index'));

    const sha = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '最初の公開\n' });

    assert.equal(git(repo, 'rev-parse', `${sha}^{tree}`).trim(), git(repo, 'rev-parse', 'HEAD^{tree}').trim());
    // 元の履歴（2 コミット）は、新しいコミットからたどれない
    assert.equal(git(repo, 'rev-list', sha).trim(), sha);
    assert.equal(git(repo, 'log', '-1', '--format=%an|%ae|%cn|%ce|%s', sha).trim(), `${AUTHOR.name}|${AUTHOR.email}|${AUTHOR.name}|${AUTHOR.email}|最初の公開`);
    // 実行できる印は、木が同じなので残る
    assert.match(git(repo, 'ls-tree', sha, 'hooks/pre-commit'), /^100755 /);
    // 元のリポジトリのブランチ・HEAD・索引・作業ツリーには触らない
    assert.equal(git(repo, 'for-each-ref'), refsBefore);
    assert.equal(git(repo, 'rev-parse', 'HEAD').trim(), headBefore);
    assert.deepEqual(readFileSync(join(repo, '.git', 'index')), indexBefore);
    assert.equal(git(repo, 'status', '--porcelain'), '');
});

test('makeCommit は、親に公開側の前のコミットを渡すと、その次のコミットを作る', () => {
    const repo = repoWith({ 'a.md': '1 版\n' });
    const first = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '最初の公開' });
    writeFileSync(join(repo, 'a.md'), '2 版\n');
    git(repo, 'commit', '-q', '-a', '-m', '2 版');
    const second = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '2 回目の公開', parent: first });
    assert.deepEqual(git(repo, 'rev-list', second).trim().split('\n'), [second, first]);
    assert.equal(git(repo, 'show', `${second}:a.md`), '2 版\n');
});

test('makeCommit は、親に元の履歴のコミットを渡されたら断る（元の履歴ごと公開されるため）', () => {
    const repo = repoWith({ 'a.md': '1 版\n' });
    writeFileSync(join(repo, 'a.md'), '2 版\n');
    git(repo, 'commit', '-q', '-a', '-m', '2 版');
    assert.throws(() => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: 'HEAD~1' }), /元の履歴/);
    assert.throws(() => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: 'HEAD' }), /元の履歴/);
});

test('makeCommit は、親の履歴に、例の物でないメールアドレスの作者がいれば断る（元の履歴とつながっていなくても）', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    // 元の履歴とつながらない、作者が個人のメールアドレスのコミット
    const env = { ...process.env, GIT_AUTHOR_NAME: 'x', GIT_AUTHOR_EMAIL: MAIL, GIT_COMMITTER_NAME: 'x', GIT_COMMITTER_EMAIL: MAIL };
    const tree = git(repo, 'rev-parse', 'HEAD^{tree}').trim();
    const stray = execFileSync('git', ['-C', repo, 'commit-tree', tree], { encoding: 'utf8', env, input: '別の根\n' }).trim();
    assert.throws(
        () => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: stray }),
        (e) => /親の履歴/.test(e.message) && !e.message.includes(MAIL),
    );
});

test('makeCommit は、作者のメールアドレスが例の物（noreply など）でなければ断り、値を出さない', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    assert.throws(
        () => tool.makeCommit(repo, 'HEAD', { name: 'jade-dev', email: MAIL, message: '公開' }),
        (e) => /メールアドレス/.test(e.message) && !e.message.includes(MAIL),
    );
});

test('commit は、この PC の一覧が空なら止まり、--no-local-words を付ければ、コミットを作って番号を出す（プッシュはしない）', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    const args = ['commit', '--name', AUTHOR.name, '--email', AUTHOR.email, '--message', '最初の公開'];

    const stopped = captured(() => tool.main(args, repo));
    assert.equal(stopped.code, 2);
    assert.match(stopped.text, /public-export-words\.txt/);

    const done = captured(() => tool.main([...args, '--no-local-words'], repo));
    assert.equal(done.code, 0, done.text);
    const sha = done.text.match(/[0-9a-f]{40}/)?.[0];
    assert.ok(sha, done.text);
    assert.equal(git(repo, 'rev-list', '--count', sha).trim(), '1');
    assert.match(done.text, /プッシュはしていません/);
});

test('commit は、外に出せない物があるコミットと、外に出せない物の入ったコミットの文では、コミットを作らない', () => {
    const repo = repoWith({ 'a.md': `${MAIL}\n` });
    const base = ['commit', '--name', AUTHOR.name, '--email', AUTHOR.email, '--no-local-words'];
    const bad = captured(() => tool.main([...base, '--message', '公開'], repo));
    assert.equal(bad.code, 1);
    assert.equal(/[0-9a-f]{40}/.test(bad.text), false);

    const clean = repoWith({ 'a.md': '本文\n' });
    const badMessage = captured(() => tool.main([...base, '--message', `連絡先は ${MAIL}`], clean));
    assert.equal(badMessage.code, 1);
    assert.equal(/[0-9a-f]{40}/.test(badMessage.text), false);
    assert.equal(badMessage.text.includes(MAIL), false);
});

/** 元の履歴とつながらないコミットを、渡した作者と文で作る（どの印からも指されない） */
function strayCommit(repo, email, message) {
    const env = { ...process.env, GIT_AUTHOR_NAME: 'x', GIT_AUTHOR_EMAIL: email, GIT_COMMITTER_NAME: 'x', GIT_COMMITTER_EMAIL: email };
    const tree = git(repo, 'rev-parse', 'HEAD^{tree}').trim();
    return execFileSync('git', ['-C', repo, 'commit-tree', tree], { encoding: 'utf8', env, input: message }).trim();
}

test('makeCommit は、親に、開発側のブランチかタグから届くコミットを渡されたら断る（元の履歴とつながっていなくても）', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    const stray = strayCommit(repo, 'x@example.com', '別の根\n');
    // どの印からも指されていなければ通る（公開用のリポジトリから取ってきた先頭は、この形）
    assert.match(tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: stray }), /^[0-9a-f]{40}$/);
    git(repo, 'branch', 'side', stray);
    assert.throws(() => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: stray }), /ブランチかタグ/);
    git(repo, 'branch', '-q', '-D', 'side');
    git(repo, 'tag', 'v-side', stray);
    assert.throws(() => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: stray }), /ブランチかタグ/);
});

test('makeCommit は、親の履歴のコミットの文に外に出せない物があれば断り、値を出さない', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    const stray = strayCommit(repo, 'x@example.com', `連絡先は ${MAIL}\n`);
    assert.throws(
        () => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '公開', parent: stray }),
        (e) => /親の履歴/.test(e.message) && !e.message.includes(MAIL),
    );
});

test('makeCommit は、作者のメールアドレスに、例の物の前に別のアドレスが付いた形を渡されたら断る', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    assert.throws(
        () => tool.makeCommit(repo, 'HEAD', { name: 'jade-dev', email: `${MAIL} @users.noreply.github.com`, message: '公開' }),
        (e) => /メールアドレス/.test(e.message) && !e.message.includes(MAIL),
    );
});

test('作ったコミットを公開用のリポジトリへ送ると、開発側のコミットは 1 つも送られない', () => {
    const repo = repoWith({ 'a.md': '1 版\n' });
    writeFileSync(join(repo, 'a.md'), '2 版\n');
    git(repo, 'commit', '-q', '-a', '-m', '2 版');
    const bare = join(tempDir(), 'public.git');
    execFileSync('git', ['init', '-q', '--bare', bare]);
    const sha = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '最初の公開' });
    git(repo, 'push', '-q', bare, `${sha}:refs/heads/main`);

    assert.deepEqual(git(bare, 'rev-list', '--all').trim().split('\n'), [sha]);
    for (const dev of git(repo, 'rev-list', 'HEAD').trim().split('\n')) {
        assert.throws(() => execFileSync('git', ['-C', bare, 'cat-file', '-e', dev], { stdio: 'pipe' }), `開発側のコミット ${dev.slice(0, 8)} が送られた`);
    }
});

test('makeCommit は、渡された物が注釈つきのタグでもマージのコミットでも、その中身だけのコミットを作る', () => {
    const repo = repoWith({ 'a.md': '本文\n' });
    git(repo, 'checkout', '-q', '-b', 'side');
    writeFileSync(join(repo, 'b.md'), '枝\n');
    git(repo, 'add', '-A');
    git(repo, 'commit', '-q', '-m', '枝');
    git(repo, 'checkout', '-q', '-');
    git(repo, 'merge', '-q', '--no-ff', 'side', '-m', 'マージ');
    git(repo, 'tag', '-a', 'v1', '-m', 'v1');
    for (const ref of ['HEAD', 'v1']) {
        const sha = tool.makeCommit(repo, ref, { ...AUTHOR, message: '公開' });
        assert.equal(git(repo, 'rev-parse', `${sha}^{tree}`).trim(), git(repo, 'rev-parse', 'HEAD^{tree}').trim());
        assert.equal(git(repo, 'rev-list', sha).trim(), sha);
    }
});

test('makeCommit は、名前つきの remote で取ってきた先頭を親に渡されたら断る（印が付くため）。URL で取ってきた FETCH_HEAD は通る', () => {
    const repo = repoWith({ 'a.md': '1 版\n' });
    const bare = join(tempDir(), 'public.git');
    execFileSync('git', ['init', '-q', '--bare', bare]);
    const first = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '最初の公開' });
    git(repo, 'push', '-q', bare, `${first}:refs/heads/main`);

    git(repo, 'fetch', '-q', bare, 'main');
    const second = tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '2 回目の公開', parent: 'FETCH_HEAD' });
    assert.deepEqual(git(repo, 'rev-list', second).trim().split('\n'), [second, first]);

    git(repo, 'remote', 'add', 'public', bare);
    git(repo, 'fetch', '-q', 'public', 'main');
    assert.throws(() => tool.makeCommit(repo, 'HEAD', { ...AUTHOR, message: '3 回目の公開', parent: 'FETCH_HEAD' }), /ブランチかタグ/);
});

test('URL の書き方（GET:/users/42）と、1 字のフォルダの下の users は、ユーザー名入りのパスとして拾わない', () => {
    assert.deepEqual(findingsOfText(['GET:/users/42 と url:/users/me', 'see /e/users/42'].join('\n')), []);
});

test('ユーザー名入りのパスは、Git Bash と WSL の形、scp と ssh の形、区切りの混ざった形も見つける', () => {
    const found = findingsOfText(
        [
            ['', 'c', 'Users', 'hanako', 'x'].join('/'),
            ['', 'mnt', 'c', 'Users', 'hanako'].join('/'),
            `git@host:${['', 'home', 'hanako', 'repo.git'].join('/')}`,
            `ssh://host${['', 'home', 'hanako', 'x'].join('/')}`,
            `${['C:', 'Users'].join('/')}\\hanako`,
            // Web の道は拾わない
            'https://example.com/home/page と https://example.com/a/users/list',
        ].join('\n'),
    );
    assert.deepEqual(
        found.map((f) => [f.line, f.kind, f.shown]),
        [1, 2, 3, 4, 5].map((line) => [line, 'ユーザー名入りのパス', 'h*****']),
    );
});
