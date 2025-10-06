// use serde_bytes::ByteBuf;
use sha1::{Digest, Sha1};

use crate::bencoding::Bencode;

// use crate::bencoding;

#[derive(Debug)]
pub struct Metainfo {
    pub announce: String,
    pub info: Info,
}

#[derive(Debug)]
pub struct Info {
    name: String,
    ///pieces maps to a string whose length is a multiple of 20.
    ///It is to be subdivided into strings of length 20
    ///each of which is the SHA1 hash of the piece at the corresponding index.
    pieces: Vec<u8>,
    ///piece length maps to the number of bytes in each piece the file is split into.
    pub piece_length: usize,
    // private: bool, TODO
    mode: Mode,
    /// Used to calculate info hash
    pub info_range: (usize, usize),
}

#[derive(Debug)]
enum Mode {
    ///In the single file case, length maps to the length of the file in bytes.
    SingleFile {
        length: usize,
    },
    MultiFile {
        files: Vec<File>,
    },
}

#[derive(Debug)]
struct File {
    length: usize,
    path: Vec<String>,
}

impl Metainfo {
    pub fn calculate_info_hash(&self, content: &[u8]) -> [u8; 20] {
        let info_range = self.info.info_range;
        let info_bytes = &content[info_range.0..info_range.1];
        
        println!(
            "The info hash: {}",
            String::from_utf8_lossy(&info_bytes[0..100])
        );
        let mut hasher = Sha1::new();
        hasher.update(&info_bytes);
        let result = hasher.finalize();
        result.into()
    }

    // 新增一个辅助函数来计算文件总长度
    pub fn total_length(&self) -> usize {
        match &self.info.mode {
            Mode::SingleFile { length } => *length,
            Mode::MultiFile { files } => files.iter().map(|f| f.length).sum(),
        }
    }

    // get_piece_hashes 函数保持不变
    pub fn get_piece_hashes(&self) -> Vec<[u8; 20]> {
        self.info
            .pieces
            .chunks_exact(20)
            .map(|chunk| chunk.try_into().unwrap())
            .collect()
    }
}

impl TryInto<Metainfo> for Bencode<'_> {
    type Error = &'static str;

    fn try_into(self) -> Result<Metainfo, Self::Error> {
        let (map, _, _) = match self {
            Bencode::Dict { data, start, end } => (data, start, end),
            _ => return Err("Metainfo should only be Dict varint of Bencode"),
        };

        let announce = map.get("announce").ok_or("Not have `announce` field")?;
        let info_bencode = map.get("info").ok_or("Not have `info` field")?;
        // let info = *info_bencode;

        let announce = announce.expect_string().to_string();
        let info: Info = info_bencode.try_into()?;

        Ok(Metainfo { announce, info })
    }
}

impl<'a> TryInto<Info> for &'a Bencode<'_> {
    type Error = &'static str;

    fn try_into(self) -> Result<Info, Self::Error> {
        let (map, start, end) = match self {
            Bencode::Dict { data, start, end } => (data, start, end),
            _ => return Err("Info should only be Dict varint of Bencode"),
        };
        let info_range = (*start, *end);
        // Ensure the correctness of `info` dict
        assert_eq!(map.contains_key("length") ^ map.contains_key("files"), true);

        let name = map.get("name").ok_or("Not have `name` field")?;
        let pieces = map.get("pieces").ok_or("Not have `pieces` field")?;
        let piece_len = map
            .get("piece length")
            .ok_or("Not have `piece length` field")?;

        let name = name.expect_string().to_string();
        let pieces = pieces.expect_bytes().to_vec();
        let piece_length = piece_len.expect_int() as usize;

        let mode = if let Some(length) = map.get("length") {
            Mode::SingleFile {
                length: length.expect_int() as usize,
            }
        } else {
            todo!("TO BE CONTINUED")
        };

        Ok(Info {
            name,
            pieces,
            piece_length,
            mode,
            info_range,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn test_bencode_into_metainfo_single_file() {
        let pieces = [0u8; 40];
        let mut info_map = BTreeMap::new();
        info_map.insert("name", Bencode::String("test.txt"));
        info_map.insert("pieces", Bencode::Bytes(&pieces)); // 2 pieces
        info_map.insert("piece length", Bencode::Int(32768));
        info_map.insert("length", Bencode::Int(1024));

        let mut metainfo_map = BTreeMap::new();
        metainfo_map.insert("announce", Bencode::String("http://tracker.example.com"));
        metainfo_map.insert(
            "info",
            Bencode::Dict {
                data: info_map,
                start: 0,
                end: 0,
            },
        );

        let bencode = Bencode::Dict {
            data: metainfo_map,
            start: 0,
            end: 0,
        };

        let metainfo: Result<Metainfo, _> = bencode.try_into();
        assert!(metainfo.is_ok());

        let metainfo = metainfo.unwrap();
        assert_eq!(metainfo.announce, "http://tracker.example.com");
        assert_eq!(metainfo.info.name, "test.txt");
        assert_eq!(metainfo.info.piece_length, 32768);
        assert_eq!(metainfo.total_length(), 1024);
        assert_eq!(metainfo.get_piece_hashes().len(), 2);
    }
}
