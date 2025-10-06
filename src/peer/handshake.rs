use std::{net::SocketAddrV4, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const PSTR: &[u8; 19] = b"BitTorrent protocol";
const PSTR_LEN: u8 = PSTR.len() as _;
pub struct HandshakeMsg {
    pstr: [u8; 19],
    reserved: [u8; 8],
    info_hash: [u8; 20],
    peer_id: [u8; 20],
}

impl HandshakeMsg {
    pub fn new(info_hash: [u8; 20], peer_id: [u8; 20]) -> Self {
        Self {
            pstr: *PSTR,
            reserved: [0u8; 8],
            info_hash,
            peer_id,
        }
    }

    pub fn to_bytes(&self) -> [u8; 68] {
        let mut bytes = [0u8; 68];
        bytes[0] = PSTR_LEN;
        bytes[1..20].copy_from_slice(&self.pstr);
        bytes[20..28].copy_from_slice(&self.reserved);
        bytes[28..48].copy_from_slice(&self.info_hash);
        bytes[48..68].copy_from_slice(&self.peer_id);

        bytes
    }

    // pub fn from_bytes(bytes: &[u8; 68]) -> Result<Self, &'static str> {
    //     if bytes[0] != 19 || &bytes[1..20] != PSTR {
    //         return Err("Invalid protocol identifier");
    //     }

    //     let mut info_hash = [0u8; 20];
    //     info_hash.copy_from_slice(&bytes[28..48]);

    //     let mut peer_id = [0u8; 20];
    //     peer_id.copy_from_slice(&bytes[48..68]);

    //     let mut reserved = [0u8; 8];
    //     reserved.copy_from_slice(&bytes[20..28]);

    //     Ok(Self {
    //         pstr: *PSTR,
    //         reserved,
    //         info_hash,
    //         peer_id,
    //     })
    // }
}

pub async fn handshake(
    peer_addr: SocketAddrV4,
    info_hash: &[u8; 20],
    my_peer_id: &[u8; 20],
) -> anyhow::Result<([u8; 20], TcpStream)> {
    let mut stream =
        tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(peer_addr)).await??;
    let handshake_message = HandshakeMsg::new(*info_hash, *my_peer_id);
    let msg_bytes = handshake_message.to_bytes();

    stream.write_all(&msg_bytes).await?;

    let mut response_buffer = [0u8; 68];
    stream.read_exact(&mut response_buffer).await?;

    if &response_buffer[28..48] != info_hash {
        return Err(anyhow::anyhow!("Peer returned different info_hash"));
    }

    let peer_id: [u8; 20] = response_buffer[48..69].try_into()?;
    Ok((peer_id, stream))
}
