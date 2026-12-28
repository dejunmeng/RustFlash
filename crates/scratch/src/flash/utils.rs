//! `flash.utils.*` 最小垫片：`ByteArray`（`ByteArrayAsset` 的基类）。
//!
//! 仅实现本 crate 及资产载体常用的读写接口；越界读取在 Flash 中抛 EOFError，
//! 这里以 `Option`/短读返回，写操作自动扩容（与 Flash 写入行为一致）。

/// `flash.utils.ByteArray` 最小模型。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByteArray {
    bytes: Vec<u8>,
    position: usize,
}

impl ByteArray {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_slice(data: &[u8]) -> Self {
        Self {
            bytes: data.to_vec(),
            position: 0,
        }
    }

    /// `length` getter。
    pub fn length(&self) -> usize {
        self.bytes.len()
    }

    /// `length` setter：扩容补 0 / 截断。
    pub fn set_length(&mut self, len: usize) {
        self.bytes.resize(len, 0);
        if self.position > len {
            self.position = len;
        }
    }

    /// `position` getter。
    pub fn position(&self) -> usize {
        self.position
    }

    /// `position` setter：超出范围时保持 Flash 语义（夹到 0..=length）。
    pub fn set_position(&mut self, pos: usize) {
        self.position = pos.min(self.bytes.len());
    }

    pub fn bytes_available(&self) -> usize {
        self.bytes.len().saturating_sub(self.position)
    }

    /// `readByte`：返回无符号字节（EOF 返回 `None`）。
    pub fn read_byte(&mut self) -> Option<u8> {
        if self.position >= self.bytes.len() {
            return None;
        }
        let b = self.bytes[self.position];
        self.position += 1;
        Some(b)
    }

    /// `writeByte`：越界写会自动扩容。
    pub fn write_byte(&mut self, b: u8) {
        if self.position >= self.bytes.len() {
            self.bytes.resize(self.position + 1, 0);
        }
        self.bytes[self.position] = b;
        self.position += 1;
    }

    /// 小端 `readUnsignedInt`。
    pub fn read_unsigned_int(&mut self) -> Option<u32> {
        if self.bytes_available() < 4 {
            return None;
        }
        let p = self.position;
        self.position += 4;
        Some(u32::from_le_bytes([
            self.bytes[p],
            self.bytes[p + 1],
            self.bytes[p + 2],
            self.bytes[p + 3],
        ]))
    }

    /// 小端 `writeUnsignedInt`。
    pub fn write_unsigned_int(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.write_byte(b);
        }
    }

    /// `writeBytes(bytes, offset, length)`：从源数组尾部追加/覆盖当前指针处。
    pub fn write_bytes(&mut self, src: &[u8]) {
        if self.position + src.len() > self.bytes.len() {
            self.bytes.resize(self.position + src.len(), 0);
        }
        self.bytes[self.position..self.position + src.len()].copy_from_slice(src);
        self.position += src.len();
    }

    /// `readBytes(bytes, offset, length)`：最多读取剩余全部字节。
    pub fn read_bytes(&mut self, len: usize) -> Vec<u8> {
        let n = len.min(self.bytes_available());
        let start = self.position;
        self.position += n;
        self.bytes[start..start + n].to_vec()
    }

    /// `clear`：清空并复位位置。
    pub fn clear(&mut self) {
        self.bytes.clear();
        self.position = 0;
    }

    /// `toString`（UTF-8 视图）。
    pub fn to_utf8_string(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }
}
