use anyhow::anyhow;
use bitvec::{order::Msb0, vec::BitVec};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub struct PeerSession {
    stream: TcpStream,
    num_pieces: usize,
}

pub enum PeerMessage {
    KeepAlive,
    Choke,
    Unchoke,
    Interested,
    NotInterested,
    Have(u32),
    ///Only ever sent as the first message
    Bitfield(BitVec<u8, Msb0>),
    Request {
        piece_idx: u32,
        block_offset: u32,
        block_size: u32,
    },
    Piece {
        index: u32,
        begin: u32,
        block: Vec<u8>,
    },
    _Cancel,
}

/// main function for a single peer work

impl PeerMessage {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            PeerMessage::Interested => vec![0, 0, 0, 1, 2],
            PeerMessage::Request {
                piece_idx: index,
                block_offset: begin,
                block_size: length,
            } => {
                let mut bytes = Vec::with_capacity(17);
                bytes.extend_from_slice(&13u32.to_be_bytes()); // Length of payload
                bytes.push(6); // ID
                bytes.extend_from_slice(&index.to_be_bytes());
                bytes.extend_from_slice(&begin.to_be_bytes());
                bytes.extend_from_slice(&length.to_be_bytes());

                bytes
            }
            _ => unimplemented!(),
        }
    }
}

impl PeerSession {
    pub fn new(stream: TcpStream, num_pieces: usize) -> Self {
        Self { stream, num_pieces }
    }

    pub async fn read_message(&mut self) -> anyhow::Result<PeerMessage> {
        let len_msg = self.stream.read_u32().await?;

        if len_msg == 0 {
            return Ok(PeerMessage::KeepAlive);
        }

        let message_id = self.stream.read_u8().await?;
        let payload_len = len_msg - 1;

        let mut payload = vec![0u8; payload_len as _];
        if payload_len > 0 {
            self.stream.read_exact(&mut payload).await?;
        }

        match message_id {
            // These don't have any valid payload
            0 => Ok(PeerMessage::Choke),
            1 => Ok(PeerMessage::Unchoke),
            2 => Ok(PeerMessage::Interested),
            3 => Ok(PeerMessage::NotInterested),
            // the index of the piece
            4 => {
                let piece_idx = self.stream.read_u32().await?;
                Ok(PeerMessage::Have(piece_idx))
            }
            //
            5 => {
                let mut bitvec = BitVec::<u8, Msb0>::from_vec(payload);
                bitvec.truncate(self.num_pieces);

                Ok(PeerMessage::Bitfield(bitvec))
            },
            // 6 => Ok(PeerMessage::Request),
            7 /*PeerMessage::Piece */ => {
                if payload_len < 8 {
                    return Err(anyhow!("Payload for Piece message is too short"));
                }

                let index = u32::from_be_bytes(payload[0..4].try_into().unwrap());
                let begin = u32::from_be_bytes(payload[4..8].try_into().unwrap());
                let block = payload[8..].to_vec();
                Ok(PeerMessage::Piece { index, begin, block })
            }
            // 8 => Ok(PeerMessage::Cancel),
            _ => {
                let mut unknown_payload = vec![0u8; payload_len as _];
                self.stream.read_exact(&mut unknown_payload).await?;

                Err(anyhow!(
                    "Received unknown or unhandled message id: {}",
                    message_id
                ))
            }
        }
    }

    pub async fn send_message(&mut self, message: PeerMessage) -> anyhow::Result<()> {
        self.stream.write_all(&message.to_bytes()).await?;
        Ok(())
    }
}
