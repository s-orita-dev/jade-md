//! 調べるときだけ（機能 alloc-count）: Rust の割り当てを数えるアロケータ。生きているバイト数と、1 MiB 以上の大きい割り当ての
//! 生きているバイト数を数え、E2E の状態（rust_heap）に出す。Private が増えたまま戻らないとき、Rust が持ったままなのか
//! （生きているバイト数が多い）、返したが OS に戻っていない・Rust の外（GPU のドライバーなど）が持つのか（少ない）を分ける。
//! 既定では入れない（配る版に、割り当てごとの数えを残さない）

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

const LARGE: usize = 1 << 20;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static LARGE_LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(size: usize) {
    let now = LIVE.fetch_add(size, Ordering::Relaxed) + size;
    PEAK.fetch_max(now, Ordering::Relaxed);
    if size >= LARGE {
        LARGE_LIVE.fetch_add(size, Ordering::Relaxed);
    }
}

fn sub(size: usize) {
    LIVE.fetch_sub(size, Ordering::Relaxed);
    if size >= LARGE {
        LARGE_LIVE.fetch_sub(size, Ordering::Relaxed);
    }
}

// SAFETY: System にそのまま渡し、数を足し引きするだけ
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        sub(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            sub(layout.size());
            add(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// [生きているバイト数, そのうち 1 MiB 以上の割り当て, 生きているバイト数の最大]（MiB）
pub fn snapshot() -> [usize; 3] {
    let mb = |a: &AtomicUsize| a.load(Ordering::Relaxed) >> 20;
    [mb(&LIVE), mb(&LARGE_LIVE), mb(&PEAK)]
}

/// 調べるときだけ: このプロセスの、使っている（MEM_COMMIT）私用（MEM_PRIVATE）の領域を、割り当ての元の番地ごとにまとめ、
/// プロセスのヒープ（GetProcessHeaps・HeapWalk）の領域の範囲と並べて返す。操作の前と後で比べ、増えた領域がヒープの物か、
/// ヒープの外で直に取った物（VirtualAlloc）か、スレッドのスタック（見張りのページを含む）かを分ける
/// （tools/bench-svg/memmap-jade.mjs）。番地は 16 進の文字列、大きさは KiB
#[cfg(windows)]
pub fn mem_map() -> serde_json::Value {
    use std::collections::BTreeMap;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Memory::{
        GetProcessHeaps, HeapLock, HeapUnlock, HeapWalk, MEM_COMMIT, MEM_PRIVATE,
        MEMORY_BASIC_INFORMATION, PAGE_GUARD, PROCESS_HEAP_ENTRY, VirtualQuery,
    };
    // 割り当ての元の番地 → [使っている KiB, 見張りのページがあるか]
    let mut blocks: BTreeMap<usize, (usize, bool)> = BTreeMap::new();
    let mut at = 0usize;
    loop {
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let got = unsafe {
            VirtualQuery(
                Some(at as *const _),
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0 {
            break;
        }
        if mbi.State == MEM_COMMIT && mbi.Type == MEM_PRIVATE {
            let e = blocks.entry(mbi.AllocationBase as usize).or_default();
            e.0 += mbi.RegionSize >> 10;
            e.1 |= (mbi.Protect.0 & PAGE_GUARD.0) != 0;
        }
        let next = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        if next <= at {
            break;
        }
        at = next;
    }
    let mut heaps = vec![HANDLE::default(); 256];
    let n = unsafe { GetProcessHeaps(&mut heaps) } as usize;
    let mut heap_list = Vec::new();
    for &heap in heaps.iter().take(n.min(heaps.len())) {
        let mut ranges = Vec::new();
        let mut committed = 0usize;
        unsafe {
            if HeapLock(heap).is_err() {
                continue;
            }
            let mut entry = PROCESS_HEAP_ENTRY::default();
            while HeapWalk(heap, &mut entry).is_ok() {
                // PROCESS_HEAP_REGION（1）: 領域。lpData から、使っている分と使っていない分の大きさ
                if entry.wFlags & 1 != 0 {
                    let r = entry.Anonymous.Region;
                    let start = entry.lpData as usize;
                    let len = r.dwCommittedSize as usize + r.dwUnCommittedSize as usize;
                    ranges.push(serde_json::json!([
                        format!("{start:x}"),
                        format!("{:x}", start + len)
                    ]));
                    committed += r.dwCommittedSize as usize;
                }
            }
            let _ = HeapUnlock(heap);
        }
        heap_list.push(serde_json::json!({
            "handle": format!("{:x}", heap.0 as usize),
            "ranges": ranges,
            "committed_kb": committed >> 10,
        }));
    }
    let blocks: Vec<_> = blocks
        .into_iter()
        .map(|(base, (kb, guard))| serde_json::json!([format!("{base:x}"), kb, guard]))
        .collect();
    serde_json::json!({ "blocks": blocks, "heaps": heap_list })
}
