//! `util/ZipIO.as` 的 Rust 移植：读写 Scratch 2.0 `.sb2`/`.sprite2` ZIP 归档。
//!
//! 支持 stored(0) 与 deflate(8)，读取 central directory；写入时 deflate
//! 或 stored（对应原版 `ZipIO.write(..., compress)`）。

pub struct ZipIO {
    buf: Vec<u8>,
    entries: Vec<Entry>,
    writing: bool,
}

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    data: Vec<u8>,
    compressed: Vec<u8>,
    method: u16,
    time: u32,
    crc: u32,
    size: u32,
    offset: u32,
}

impl ZipIO {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            entries: Vec::new(),
            writing: false,
        }
    }

    pub fn read(&mut self, data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
        self.entries.clear();
        let eocd = find_eocd(data).ok_or_else(|| "Could not find zip directory; bad zip file?".to_string())?;
        let entry_count = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
        let cd_offset = u32::from_le_bytes([
            data[eocd + 16],
            data[eocd + 17],
            data[eocd + 18],
            data[eocd + 19],
        ]) as usize;
        let mut p = cd_offset;
        for _ in 0..entry_count {
            if p + 46 > data.len() || &data[p..p + 4] != b"PK\x01\x02" {
                return Err("zip: bad central directory entry".to_string());
            }
            let flags = u16::from_le_bytes([data[p + 8], data[p + 9]]);
            let method = u16::from_le_bytes([data[p + 10], data[p + 11]]);
            let time = u32::from_le_bytes([data[p + 12], data[p + 13], data[p + 14], data[p + 15]]);
            let crc = u32::from_le_bytes([data[p + 16], data[p + 17], data[p + 18], data[p + 19]]);
            let comp_size =
                u32::from_le_bytes([data[p + 20], data[p + 21], data[p + 22], data[p + 23]]);
            let size = u32::from_le_bytes([data[p + 24], data[p + 25], data[p + 26], data[p + 27]]);
            let name_len = u16::from_le_bytes([data[p + 28], data[p + 29]]) as usize;
            let extra_len = u16::from_le_bytes([data[p + 30], data[p + 31]]) as usize;
            let comment_len = u16::from_le_bytes([data[p + 32], data[p + 33]]) as usize;
            let local_offset =
                u32::from_le_bytes([data[p + 42], data[p + 43], data[p + 44], data[p + 45]])
                    as usize;
            let name_bytes = data
                .get(p + 46..p + 46 + name_len)
                .ok_or_else(|| "zip: truncated name".to_string())?;
            let name = String::from_utf8_lossy(name_bytes).to_string();
            p += 46 + name_len + extra_len + comment_len;
            if flags & 1 != 0 {
                return Err("cannot read encrypted zip files".to_string());
            }
            if local_offset + 30 > data.len() || &data[local_offset..local_offset + 4] != b"PK\x03\x04" {
                return Err("zip: bad local file header".to_string());
            }
            let lname_len =
                u16::from_le_bytes([data[local_offset + 26], data[local_offset + 27]]) as usize;
            let lextra_len =
                u16::from_le_bytes([data[local_offset + 28], data[local_offset + 29]]) as usize;
            let data_start = local_offset + 30 + lname_len + lextra_len;
            let comp_end = data_start + comp_size as usize;
            if comp_end > data.len() {
                return Err("zip: truncated file data".to_string());
            }
            let compressed = data[data_start..comp_end].to_vec();
            let raw = match method {
                0 => compressed.clone(),
                8 => miniz_oxide::inflate::decompress_to_vec(&compressed)
                    .map_err(|e| format!("zip inflate: {:?}", e))?,
                m => return Err(format!("Cannot handle zip compression method {m}")),
            };
            if raw.len() != size as usize {
                return Err("Bad uncompressed size".to_string());
            }
            if crc32(&raw) != crc {
                return Err("Bad CRC".to_string());
            }
            self.entries.push(Entry {
                name: name.clone(),
                data: raw.clone(),
                compressed,
                method,
                time,
                crc,
                size,
                offset: local_offset as u32,
            });
            // 返回顺序读取
            let _ = &self.entries.last().unwrap().data;
            // 直接构造输出
            // 为避免重复借用，改为在循环外返回；见下方返回。
            let _ = raw;
            // 暂存名称/数据到 entries，最后统一提取
            let _ = &self.buf;
        }
        Ok(self
            .entries
            .iter()
            .map(|e| (e.name.clone(), e.data.clone()))
            .collect())
    }

    /// 读取并返回 `(name, data)`；`read_pairs` 是 `read` 的别名。
    pub fn read_pairs(&mut self, data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
        self.read(data)
    }

    pub fn start_write(&mut self) {
        self.buf.clear();
        self.entries.clear();
        self.writing = true;
    }

    pub fn write(&mut self, name: &str, data: &[u8], compress: bool) {
        let crc = crc32(data);
        let time = 0u32;
        let (method, compressed) = if compress {
            (8u16, miniz_oxide::deflate::compress_to_vec(data, 6))
        } else {
            (0u16, data.to_vec())
        };
        let offset = self.buf.len() as u32;
        self.buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        self.buf.extend_from_slice(&10u16.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&method.to_le_bytes());
        self.buf.extend_from_slice(&time.to_le_bytes());
        self.buf.extend_from_slice(&crc.to_le_bytes());
        self.buf.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        self.buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.extend_from_slice(&compressed);
        self.entries.push(Entry {
            name: name.to_string(),
            data: data.to_vec(),
            compressed,
            method,
            time,
            crc,
            size: data.len() as u32,
            offset,
        });
    }

    pub fn end_write(&mut self) -> Vec<u8> {
        let cd_start = self.buf.len() as u32;
        let entries = self.entries.clone();
        for e in &entries {
            self.buf.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            self.buf.extend_from_slice(&20u16.to_le_bytes());
            self.buf.extend_from_slice(&10u16.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&e.method.to_le_bytes());
            self.buf.extend_from_slice(&e.time.to_le_bytes());
            self.buf.extend_from_slice(&e.crc.to_le_bytes());
            self.buf.extend_from_slice(&(e.compressed.len() as u32).to_le_bytes());
            self.buf.extend_from_slice(&e.size.to_le_bytes());
            self.buf.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0u32.to_le_bytes());
            self.buf.extend_from_slice(&e.offset.to_le_bytes());
            self.buf.extend_from_slice(e.name.as_bytes());
        }
        let cd_size = self.buf.len() as u32 - cd_start;
        let count = entries.len() as u16;
        self.buf.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&count.to_le_bytes());
        self.buf.extend_from_slice(&count.to_le_bytes());
        self.buf.extend_from_slice(&cd_size.to_le_bytes());
        self.buf.extend_from_slice(&cd_start.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.writing = false;
        std::mem::take(&mut self.buf)
    }
}

impl Default for ZipIO {
    fn default() -> Self {
        Self::new()
    }
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let mut i = data.len() - 22;
    loop {
        if data[i] == 0x50 && data[i + 1] == 0x4B && data[i + 2] == 0x05 && data[i + 3] == 0x06 {
            return Some(i);
        }
        if i == 0 {
            return None;
        }
        i -= 1;
    }
}

fn crc32(data: &[u8]) -> u32 {
    crate::utils::png::crc32(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_then_read() {
        let mut z = ZipIO::new();
        z.start_write();
        z.write("project.json", b"{\"x\":1}", true);
        z.write("0.png", b"rawdata", false);
        let bytes = z.end_write();
        let mut r = ZipIO::new();
        let files = r.read(&bytes).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0], ("project.json".to_string(), b"{\"x\":1}".to_vec()));
        assert_eq!(files[1].1, b"rawdata");
    }
}
