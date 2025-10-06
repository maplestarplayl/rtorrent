use std::{net::SocketAddrV4, sync::Arc};

use anyhow::anyhow;
use sha1::{Digest, Sha1};
use tokio::sync::{Mutex, mpsc};

use crate::{
    manager::{DownlaodPiece, State},
    peer::{
        handshake::handshake,
        peer_session::{PeerMessage, PeerSession},
    },
};

const BLOCK_SIZE: u32 = 1 << 14;

mod handshake;
mod peer_session;

// TODO: Maybe we should reduce the download unit from a piece to a block
pub async fn peer_worker(
    peer_addr: SocketAddrV4,
    info_hash: [u8; 20],
    my_peer_id: [u8; 20],
    state: Arc<Mutex<State>>,
    piece_tx: mpsc::Sender<DownlaodPiece>,
) -> anyhow::Result<()> {
    let (_, stream) = handshake(peer_addr, &info_hash, &my_peer_id).await?;
    // let num_pieces = state.lock().await.metainfo.get_piece_hashes().len();
    let num_pieces = state.lock().await.metainfo.get_piece_hashes().len();
    let mut session = PeerSession::new(stream, num_pieces);

    let bitfiedld = match session.read_message().await? {
        PeerMessage::Bitfield(bit_vec) => bit_vec,
        _ => {
            return Err(anyhow!(
                "Should receive Bitfield message from: {}",
                peer_addr
            ));
        }
    };

    // TODO: Optimize for those don't have any blocks
    session.send_message(PeerMessage::Interested).await?;
    loop {
        match session.read_message().await? {
            PeerMessage::Unchoke => break, // success
            PeerMessage::Choke | PeerMessage::KeepAlive | PeerMessage::Have(_) => continue,
            _ => return Err(anyhow!("Receive Unexpected Message")),
        }
    }

    loop {
        let (piece_to_download, piece_length, piece_hash);
        {
            let mut state_guard = state.lock().await;
            //TODO: Optimize the piece-choose algorithm, following the spec
            //Maybe we could use `BinaryHeap` to sort the priority
            let target_piece = (0..num_pieces).find(|&i| {
                bitfiedld[i] && !state_guard.have_pieces[i] && !state_guard.in_progress_pieces[i]
            });

            if let Some(idx) = target_piece {
                state_guard.in_progress_pieces.set(idx, true);
                let p_len = state_guard.metainfo.info.piece_length;
                let total_len = state_guard.metainfo.total_length();

                piece_to_download = idx;
                piece_length = if idx == num_pieces - 1 {
                    total_len - p_len * (num_pieces - 1)
                } else {
                    p_len
                };
                piece_hash = state_guard.metainfo.get_piece_hashes()[idx];
            } else {
                break; // No available pieces, terminate the task
            }
        }

        let piece_data = download_piece(
            &mut session,
            piece_to_download as u32,
            piece_length,
            &piece_hash,
        )
        .await;
        let mut state_guard = state.lock().await;
        match piece_data {
            Ok(data) => {
                println!("[{}] 成功下载 piece #{}", peer_addr, piece_to_download);

                state_guard.have_pieces.set(piece_to_download, true);
                state_guard.in_progress_pieces.set(piece_to_download, false);

                piece_tx
                    .send(DownlaodPiece {
                        index: piece_to_download,
                        data,
                    })
                    .await?;
            }
            Err(e) => {
                eprint!(
                    "[{}]  Failed to download piece #{}, error: {}",
                    peer_addr, piece_to_download, e
                );
                state_guard.in_progress_pieces.set(piece_to_download, false);
            }
        }
    }

    Ok(())
}

async fn download_piece(
    session: &mut PeerSession,
    piece_idx: u32,
    piece_length: usize,
    piece_hash: &[u8; 20],
) -> anyhow::Result<Vec<u8>> {
    let mut piece_buffer = vec![0u8; piece_length];
    let num_blocks = (piece_length as f64 / BLOCK_SIZE as f64).ceil() as u32;

    for block_idx in 0..num_blocks {
        let block_offset = block_idx * BLOCK_SIZE;
        let current_block_size = if block_idx == num_blocks - 1 {
            piece_length as u32 - block_offset
        } else {
            BLOCK_SIZE
        };

        session
            .send_message(PeerMessage::Request {
                piece_idx,
                block_offset,
                block_size: current_block_size,
            })
            .await?;
    }

    let mut downloaded_blocks = 0;
    while downloaded_blocks < num_blocks {
        match session.read_message().await? {
            PeerMessage::Piece {
                index,
                begin,
                block,
            } if index == piece_idx => {
                piece_buffer[begin as usize..(begin as usize + block.len())]
                    .copy_from_slice(&block);
                downloaded_blocks += 1;
            }
            _ => {}
        }
    }

    let calculated_hash: [u8; 20] = Sha1::digest(&piece_buffer).into();
    if calculated_hash == *piece_hash {
        Ok(piece_buffer)
    } else {
        Err(anyhow!("Mismatched Hash"))
    }
}
