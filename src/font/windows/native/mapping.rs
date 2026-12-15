//! 唯讀字型映射。只接受已經過本機路徑篩選嘅檔案，唔建立可寫或可執行頁面。
use super::Result;
use ab_glyph::FontRef;
use std::{
    fs::File,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ},
    System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
        PAGE_READONLY, UnmapViewOfFile,
    },
};

pub(super) struct View {
    base: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    _file: File,
}

pub(super) fn open(path: &Path, limit: usize) -> Result<View> {
    // 保留檔案控制代碼，拒絕並行寫入或截短。容許系統用新檔案取代舊路徑。
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(path)
        .map_err(|_| "Windows font file unavailable")?;
    let meta = file
        .metadata()
        .map_err(|_| "Windows font metadata unavailable")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > limit as u64 {
        return Err("invalid Windows font file size");
    }
    let len = meta.len() as usize;
    // SAFETY: 有效唯讀檔案，匿名映射大小取自原檔。視圖有獨立引用，成功或失敗均關閉映射控制代碼。
    let base = unsafe {
        let section = CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null());
        if section.is_null() {
            return Err("Windows font mapping unavailable");
        }
        let base = MapViewOfFile(section, FILE_MAP_READ, 0, 0, len);
        CloseHandle(section);
        base
    };
    if base.Value.is_null() {
        return Err("Windows font view unavailable");
    }
    Ok(View {
        base,
        len,
        _file: file,
    })
}

impl AsRef<[u8]> for View {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: 映射長度已核對，唯讀切片嘅壽命受 View 限制。
        unsafe { std::slice::from_raw_parts(self.base.Value.cast(), self.len) }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: View 獨佔呢次成功映射，釋放一次，之後先關閉檔案。
        unsafe {
            UnmapViewOfFile(self.base);
        }
    }
}

pub(crate) struct MappedFont {
    font: FontRef<'static>,
    _view: View,
}

impl View {
    pub(super) fn face(self, index: u32) -> Option<MappedFont> {
        // SAFETY: 視圖基址唔會因為移動 View 改變。私有欄位確保先銷毀解析結果，
        // 再解除映射。唯一公開借用 font() 將兩層壽命一併縮短至 &self。
        let bytes = unsafe { std::slice::from_raw_parts(self.base.Value.cast(), self.len) };
        let font = FontRef::try_from_slice_and_index(bytes, index).ok()?;
        Some(MappedFont { font, _view: self })
    }
}

impl MappedFont {
    pub(crate) fn font(&self) -> &FontRef<'_> {
        &self.font
    }
}
