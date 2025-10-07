use std::{net::SocketAddrV4, sync::Arc};

use bitvec::{order::Msb0, vec::BitVec};
use tokio::sync::{Mutex, mpsc};

use crate::metainfo::Metainfo;
use crate::peer::peer_worker;

pub(crate) struct State {
    pub metainfo: Metainfo,
    pub have_pieces: BitVec<u8, Msb0>,
    pub in_progress_pieces: BitVec<u8, Msb0>,
}

#[derive(Debug)]
pub(crate) struct DownlaodPiece {
    pub(crate) index: usize,
    pub(crate) data: Vec<u8>,
}

pub struct DownloadManager {
    state: Arc<Mutex<State>>,
    pieces: Vec<DownlaodPiece>,
}

impl DownloadManager {
    pub fn new(metainfo: Metainfo) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                have_pieces: Default::default(),
                in_progress_pieces: Default::default(),
                metainfo,
            })),
            pieces: Default::default(),
        }
    }
    /// Main fn to start and manage the download process
    pub async fn start(
        &mut self,
        peers: &[SocketAddrV4],
        info_hash: [u8; 20],
    ) -> anyhow::Result<()> {
        let (tx, mut piece_rx) = mpsc::channel(100);
        let state_guard = self.state.lock().await;
        let num_pieces = state_guard.metainfo.get_piece_hashes().len();
        drop(state_guard);

        //TODO: constraint the peers' num to connect
        //Maybe use `stream`
        for &peer_addr in peers {
            let state = self.state.clone();
            let tx = tx.clone();
            // You need to define or pass `info_hash` and `my_peer_id` here
            // For example, if they are fields or can be derived from metainfo:
            let my_peer_id = [0u8; 20]; // replace with actual peer id

            tokio::spawn(async move {
                match peer_worker(peer_addr, info_hash, my_peer_id, state, tx).await {
                    Ok(_) => {}
                    Err(_) => eprintln!(""),
                }
            });
        }

        let mut pieces_download = 0;
        while pieces_download < num_pieces {
            if let Some(piece) = piece_rx.recv().await {
                pieces_download += 1;
                
            } else {
                break;
            }
        }
        Ok(())
    }
}
