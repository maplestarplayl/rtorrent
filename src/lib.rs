use crate::metainfo::Metainfo;

pub(crate) mod bencoding;
pub(crate) mod metainfo;
pub(crate) mod peer;
pub mod tracker;
pub mod manager;
pub mod dht;


pub fn parse(data: &[u8]) -> Result<Metainfo, String> {
    let (bencode, _) = bencoding::parse_bencode(data)?;
    println!("{}", bencode);

    let metainfo: Metainfo = bencode.try_into()?;

    Ok(metainfo)
}


#[cfg(test)]
mod tests {
    use super::bencoding::*;
    use std::{fs::File, io::Read};

    #[test]
    fn parse_torrent_file() {
        let mut file = File::open(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/materials/single.torrent"
        ))
        .expect("file not found");

        let mut buf = vec![0u8; file.metadata().unwrap().len() as _];
        file.read_exact(&mut buf)
            .expect("Failed to read file to string");

        let (dict, _) = parse_bencode(&buf).expect("failed to parse");
        println!("{}", dict);
    }
}
