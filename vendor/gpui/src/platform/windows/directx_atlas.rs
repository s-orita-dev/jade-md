use std::time::{Duration, Instant};

use collections::{FxHashMap, FxHashSet};
use etagere::BucketedAtlasAllocator;
use parking_lot::Mutex;
use windows::Win32::Graphics::{
    Direct3D11::{
        D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
        ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
    },
    Dxgi::Common::*,
};

use crate::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, PlatformAtlas,
    Point, Size, platform::AtlasTextureList,
};

pub(crate) struct DirectXAtlas(Mutex<DirectXAtlasState>);

struct DirectXAtlasState {
    device: ID3D11Device,
    device_context: ID3D11DeviceContext,
    monochrome_textures: AtlasTextureList<DirectXAtlasTexture>,
    polychrome_textures: AtlasTextureList<DirectXAtlasTexture>,
    tiles_by_key: FxHashMap<AtlasKey, AtlasTile>,
    /// jade-rs: 大きすぎて断った物（上限を超える。何度試しても同じなので、remove まで覚える）
    too_large: FxHashSet<AtlasKey>,
    /// jade-rs: 割り当てに失敗した物（GPU のメモリが足りない、など。一時の物でありうる）。描くたびに作り直さないよう覚え、
    ///   RETRY_FAILED_AFTER が過ぎるか、テクスチャを捨てて空きができたら、もう一度だけ試す
    failed: FxHashMap<AtlasKey, Failed>,
    /// jade-rs: テクスチャを捨てた回数（failed の物を、空きができたときに試し直すため）
    freed: u64,
}

/// jade-rs: 割り当てに失敗した物を、もう一度試すまでの時間。元は失敗した物を窓を閉じるまで試し直さず、
///   字（remove が来ない）は、一時の失敗でも二度と出なかった。描くたびに試すと、元の不具合（毎コマ作り直す）に戻るので、間を空ける
const RETRY_FAILED_AFTER: Duration = Duration::from_secs(2);

/// jade-rs: 割り当てに失敗したときの記録
struct Failed {
    at: Instant,
    /// 失敗したときの freed（これより増えていれば、空きができたので試し直す）
    freed: u64,
}

/// テクスチャの 1 辺の上限。See:
/// https://learn.microsoft.com/en-us/windows/win32/direct3d11/overviews-direct3d-11-resources-limits
/// jade-rs: 装置の機能の水準から決めた値（assets.rs の max_image_side。11_x は 16384、10_x は 8192）。
///   元は 16384 の決め打ちで、10_x の装置では 8192〜16384 のテクスチャを作れなかった
fn max_atlas_size() -> Size<DevicePixels> {
    let side = DevicePixels(crate::max_image_side() as i32);
    Size {
        width: side,
        height: side,
    }
}

/// jade-rs: 捨てたテクスチャを数える（e2e.rs の e2e_atlas_textures）
impl Drop for DirectXAtlasTexture {
    fn drop(&mut self) {
        crate::e2e::note_atlas_texture(self.bytes(), false);
    }
}

struct DirectXAtlasTexture {
    id: AtlasTextureId,
    bytes_per_pixel: u32,
    allocator: BucketedAtlasAllocator,
    texture: ID3D11Texture2D,
    view: [Option<ID3D11ShaderResourceView>; 1],
    live_atlas_keys: u32,
}

impl DirectXAtlas {
    pub(crate) fn new(device: &ID3D11Device, device_context: &ID3D11DeviceContext) -> Self {
        DirectXAtlas(Mutex::new(DirectXAtlasState {
            device: device.clone(),
            device_context: device_context.clone(),
            monochrome_textures: Default::default(),
            polychrome_textures: Default::default(),
            tiles_by_key: Default::default(),
            too_large: Default::default(),
            failed: Default::default(),
            freed: 0,
        }))
    }

    pub(crate) fn get_texture_view(
        &self,
        id: AtlasTextureId,
    ) -> [Option<ID3D11ShaderResourceView>; 1] {
        let lock = self.0.lock();
        let tex = lock.texture(id);
        tex.view.clone()
    }

    pub(crate) fn handle_device_lost(
        &self,
        device: &ID3D11Device,
        device_context: &ID3D11DeviceContext,
    ) {
        let mut lock = self.0.lock();
        lock.device = device.clone();
        lock.device_context = device_context.clone();
        lock.monochrome_textures = AtlasTextureList::default();
        lock.polychrome_textures = AtlasTextureList::default();
        lock.tiles_by_key.clear();
        lock.too_large.clear();
        lock.failed.clear();
    }
}

impl PlatformAtlas for DirectXAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: &AtlasKey,
        build: &mut dyn FnMut() -> anyhow::Result<
            Option<(Size<DevicePixels>, std::borrow::Cow<'a, [u8]>)>,
        >,
    ) -> anyhow::Result<Option<AtlasTile>> {
        let mut lock = self.0.lock();
        if let Some(tile) = lock.tiles_by_key.get(key) {
            Ok(Some(tile.clone()))
        } else if lock.too_large.contains(key) {
            // jade-rs: 一度断った画像は、描くたびに断り直さない（誤りの記録も 1 回だけにする）
            Ok(None)
        } else {
            // jade-rs: 割り当てに失敗した物は、時間が過ぎるか空きができるまで試さない。試し直しで失敗しても、誤りは返さない
            //   （初めの 1 回だけ返す）
            let retry = match lock.failed.get(key) {
                Some(f) if f.at.elapsed() < RETRY_FAILED_AFTER && f.freed == lock.freed => {
                    return Ok(None);
                }
                Some(_) => true,
                None => false,
            };
            if retry {
                crate::e2e::count_atlas_retry();
                // jade-rs: 試す前に、失敗の記録を今に書き直す。画素を作る（build）のに失敗して下で抜けても、次に試すのは
                //   また RETRY_FAILED_AFTER の後になる（元は書き直さずに抜け、次のコマから描くたびに試し直した。
                //   メモリが足りないときは、大きい SVG を画素にし直すのも失敗しやすい。2026-11-30 のレビュー）
                let freed = lock.freed;
                lock.failed.insert(
                    key.clone(),
                    Failed {
                        at: Instant::now(),
                        freed,
                    },
                );
            }
            // E2E の口: 試し直しのときに、画素を作るのに失敗させる（e2e.rs の e2e_fail_retry_builds。E2E でなければ何もしない）
            let built = if retry && crate::e2e::e2e_retry_build_fails() {
                Err(anyhow::anyhow!("E2E: failed to build"))
            } else {
                build()
            };
            let Some((size, bytes)) = built? else {
                return Ok(None);
            };
            // jade-rs: 1 辺が上限を超える画像は、テクスチャを作らずに断る。元は上限で切り詰めたテクスチャを作ってから
            //   割り当てに失敗し、作ったテクスチャを一覧に残したまま捨てなかった。描くたびに作るので、1 コマで
            //   64〜80 MB ずつ増え、60 GB で落ちた（tools/bench-svg の測り。2026-11-30）
            let max = max_atlas_size();
            if size.width > max.width || size.height > max.height {
                lock.failed.remove(key);
                lock.too_large.insert(key.clone());
                crate::e2e::count_atlas_failure(e2e_key_hash(key), retry);
                anyhow::bail!(
                    "image too large for a texture: {}x{} (max {}x{})",
                    size.width.0,
                    size.height.0,
                    max.width.0,
                    max.height.0
                );
            }
            // jade-rs: 割り当てに失敗した物も、理由を問わず（装置の上限・GPU のメモリが足りない、など）覚えて、次のコマから
            //   作り直さない。元は覚えず、描くたびにテクスチャを作ろうとして失敗し、誤りを毎コマ記録した。
            //   失敗している間は描けないので、描く側（window.rs の paint_glyph など）は None を描かずに終える
            let Some(tile) = lock.allocate(size, key.texture_kind()) else {
                let freed = lock.freed;
                lock.failed.insert(
                    key.clone(),
                    Failed {
                        at: Instant::now(),
                        freed,
                    },
                );
                crate::e2e::count_atlas_failure(e2e_key_hash(key), retry);
                if retry {
                    return Ok(None);
                }
                anyhow::bail!(
                    "failed to allocate a texture: {}x{}",
                    size.width.0,
                    size.height.0
                );
            };
            lock.failed.remove(key);
            let texture = lock.texture(tile.texture_id);
            texture.upload(&lock.device_context, tile.bounds, &bytes);
            lock.tiles_by_key.insert(key.clone(), tile.clone());
            Ok(Some(tile))
        }
    }

    fn remove(&self, key: &AtlasKey) {
        let mut lock = self.0.lock();
        lock.too_large.remove(key);
        lock.failed.remove(key);

        let Some(id) = lock.tiles_by_key.remove(key).map(|tile| tile.texture_id) else {
            return;
        };

        let textures = match id.kind {
            AtlasTextureKind::Monochrome => &mut lock.monochrome_textures,
            AtlasTextureKind::Polychrome => &mut lock.polychrome_textures,
        };

        let Some(texture_slot) = textures.textures.get_mut(id.index as usize) else {
            return;
        };

        if let Some(mut texture) = texture_slot.take() {
            texture.decrement_ref_count();
            if texture.is_unreferenced() {
                textures.free_list.push(texture.id.index as usize);
                lock.tiles_by_key.remove(key);
                // jade-rs: 空きができたので、割り当てに失敗した物を、次に描くときに試し直す
                lock.freed += 1;
                // jade-rs: Direct3D 11 は、捨てたテクスチャの領域を、次に送る（Flush・Present）まで返さない。窓が描かない
                //   間（見えていないタブの絵を縮めた後など）は、描くまで数秒〜十数秒返らず、Private に残った（画像のタブ 10 で
                //   +165 MB が 5〜10 秒。2026-12-01）。テクスチャを捨てた時に送って、すぐ返させる（捨てる時だけ。描く手間は無い）
                drop(texture);
                unsafe { lock.device_context.Flush() };
            } else {
                *texture_slot = Some(texture);
            }
        }
    }
}

impl DirectXAtlasState {
    fn allocate(
        &mut self,
        size: Size<DevicePixels>,
        texture_kind: AtlasTextureKind,
    ) -> Option<AtlasTile> {
        {
            let textures = match texture_kind {
                AtlasTextureKind::Monochrome => &mut self.monochrome_textures,
                AtlasTextureKind::Polychrome => &mut self.polychrome_textures,
            };

            if let Some(tile) = textures
                .iter_mut()
                .rev()
                .find_map(|texture| texture.allocate(size))
            {
                return Some(tile);
            }
        }

        let texture = self.push_texture(size, texture_kind)?;
        texture.allocate(size)
    }

    fn push_texture(
        &mut self,
        min_size: Size<DevicePixels>,
        kind: AtlasTextureKind,
    ) -> Option<&mut DirectXAtlasTexture> {
        const DEFAULT_ATLAS_SIZE: Size<DevicePixels> = Size {
            width: DevicePixels(1024),
            height: DevicePixels(1024),
        };
        let size = min_size.min(&max_atlas_size()).max(&DEFAULT_ATLAS_SIZE);
        let pixel_format;
        let bind_flag;
        let bytes_per_pixel;
        match kind {
            AtlasTextureKind::Monochrome => {
                pixel_format = DXGI_FORMAT_R8_UNORM;
                bind_flag = D3D11_BIND_SHADER_RESOURCE;
                bytes_per_pixel = 1;
            }
            AtlasTextureKind::Polychrome => {
                pixel_format = DXGI_FORMAT_B8G8R8A8_UNORM;
                bind_flag = D3D11_BIND_SHADER_RESOURCE;
                bytes_per_pixel = 4;
            }
        }
        let texture_desc = D3D11_TEXTURE2D_DESC {
            Width: size.width.0 as u32,
            Height: size.height.0 as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: pixel_format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind_flag.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        // jade-rs の E2E: 1 辺が JADE_E2E_FAIL_TEXTURE_ABOVE より大きいテクスチャは、作るのに失敗したことにする
        //   （e2e.rs の e2e_fail_textures_above。E2E でなければ何もしない）
        if crate::e2e::e2e_texture_fails(size.width.0.max(size.height.0) as u32) {
            return None;
        }
        let mut texture: Option<ID3D11Texture2D> = None;
        unsafe {
            // This only returns None if the device is lost, which we will recreate later.
            // So it's ok to return None here.
            self.device
                .CreateTexture2D(&texture_desc, None, Some(&mut texture))
                .ok()?;
        }
        let texture = texture.unwrap();

        let texture_list = match kind {
            AtlasTextureKind::Monochrome => &mut self.monochrome_textures,
            AtlasTextureKind::Polychrome => &mut self.polychrome_textures,
        };
        let index = texture_list.free_list.pop();
        let view = unsafe {
            let mut view = None;
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
                .ok()?;
            [view]
        };
        let atlas_texture = DirectXAtlasTexture {
            id: AtlasTextureId {
                index: index.unwrap_or(texture_list.textures.len()) as u32,
                kind,
            },
            bytes_per_pixel,
            allocator: etagere::BucketedAtlasAllocator::new(size.into()),
            texture,
            view,
            live_atlas_keys: 0,
        };
        crate::e2e::note_atlas_texture(atlas_texture.bytes(), true);
        if let Some(ix) = index {
            texture_list.textures[ix] = Some(atlas_texture);
            texture_list.textures.get_mut(ix).unwrap().as_mut()
        } else {
            texture_list.textures.push(Some(atlas_texture));
            texture_list.textures.last_mut().unwrap().as_mut()
        }
    }

    fn texture(&self, id: AtlasTextureId) -> &DirectXAtlasTexture {
        let textures = match id.kind {
            crate::AtlasTextureKind::Monochrome => &self.monochrome_textures,
            crate::AtlasTextureKind::Polychrome => &self.polychrome_textures,
        };
        textures[id.index as usize].as_ref().unwrap()
    }
}

impl DirectXAtlasTexture {
    fn allocate(&mut self, size: Size<DevicePixels>) -> Option<AtlasTile> {
        let allocation = self.allocator.allocate(size.into())?;
        let tile = AtlasTile {
            texture_id: self.id,
            tile_id: allocation.id.into(),
            bounds: Bounds {
                origin: allocation.rectangle.min.into(),
                size,
            },
            padding: 0,
        };
        self.live_atlas_keys += 1;
        Some(tile)
    }

    fn upload(
        &self,
        device_context: &ID3D11DeviceContext,
        bounds: Bounds<DevicePixels>,
        bytes: &[u8],
    ) {
        unsafe {
            device_context.UpdateSubresource(
                &self.texture,
                0,
                Some(&D3D11_BOX {
                    left: bounds.left().0 as u32,
                    top: bounds.top().0 as u32,
                    front: 0,
                    right: bounds.right().0 as u32,
                    bottom: bounds.bottom().0 as u32,
                    back: 1,
                }),
                bytes.as_ptr() as _,
                bounds.size.width.to_bytes(self.bytes_per_pixel as u8),
                0,
            );
        }
    }

    /// jade-rs: テクスチャのバイト数（e2e.rs の note_atlas_texture）
    fn bytes(&self) -> u64 {
        let size = self.allocator.size();
        size.width as u64 * size.height as u64 * self.bytes_per_pixel as u64
    }

    fn decrement_ref_count(&mut self) {
        self.live_atlas_keys -= 1;
    }

    fn is_unreferenced(&mut self) -> bool {
        self.live_atlas_keys == 0
    }
}

impl From<Size<DevicePixels>> for etagere::Size {
    fn from(size: Size<DevicePixels>) -> Self {
        etagere::Size::new(size.width.into(), size.height.into())
    }
}

impl From<etagere::Point> for Point<DevicePixels> {
    fn from(value: etagere::Point) -> Self {
        Point {
            x: DevicePixels::from(value.x),
            y: DevicePixels::from(value.y),
        }
    }
}

/// E2E で、失敗した物の作り直しを見分けるための鍵の hash（e2e.rs の count_atlas_failure）
fn e2e_key_hash(key: &AtlasKey) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}
