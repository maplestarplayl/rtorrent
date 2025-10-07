use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::Arc, time::Duration,
};

use serde_bytes::ByteBuf;
use tokio::{
    net::UdpSocket,
    sync::{Mutex, mpsc},
};

use crate::dht::{
    krpc::{KrpcArgs, KrpcMessage},
    node::{Node, RoutingTable},
};

pub mod krpc;
pub mod node;

const BOOTSTRAP_NODES: &[&str] = &[
    "router.bittorrent.com:6881",
    "dht.transmissionbt.com:6881",
    "router.utorrent.com:6881",
];
const K_BUCKET_SIZE: usize = 8;
const ALPHA: usize = 3; // concurrent query 

pub struct Dht {
    socket: Arc<UdpSocket>,
    my_id: [u8; 20],
    routing_table: Arc<Mutex<RoutingTable>>,
    pending_queries: Arc<Mutex<HashMap<ByteBuf, mpsc::Sender<KrpcMessage>>>>,
}

impl Dht {
    pub async fn new(bind_addr: &str) -> anyhow::Result<Self> {
        let socket = Arc::new(UdpSocket::bind(bind_addr).await?);
        let my_id = rand::random();

        Ok(Self {
            socket,
            my_id,
            routing_table: Arc::new(Mutex::new(RoutingTable::new(200))),
            pending_queries: Arc::new(Mutex::new(HashMap::default())),
        })
    }

    pub async fn run_listener(&self) {
        let mut buf = vec![0u8; 1500];
        loop {
            if let Ok((len, _)) = self.socket.recv_from(&mut buf).await {
                if let Ok(message) = serde_bencode::from_bytes::<KrpcMessage>(&buf[..len]) {
                    if message.message_type == "r" || message.message_type == "e" {
                        let mut queries = self.pending_queries.lock().await;
                        // if there is task waiting for the transaction id to reponse, send msg to it
                        if let Some(sender) = queries.remove(&message.transaction_id) {
                            _ = sender.send(message).await;
                        }
                    }
                }
            }
        }
    }

    pub async fn bootstrap(&self) -> anyhow::Result<()> {
        println!("[DHT] 开始网络引导...");
        for addr in BOOTSTRAP_NODES {
            self.send_find_node_query(addr.parse()?, ByteBuf::from(self.my_id.to_vec()))
                .await?;
        }
        Ok(())
    }

    /// 为一个 info_hash 查找 peers。
    pub async fn get_peers(&self, info_hash: [u8; 20]) -> anyhow::Result<Vec<SocketAddrV4>> {
        // 1. 初始化
        let mut nodes_to_query = BTreeMap::new();
        let mut queried_nodes = HashSet::new();

        let initial_nodes = self
            .routing_table
            .lock()
            .await
            .get_closet_nodes(&info_hash, K_BUCKET_SIZE);
        for node in initial_nodes {
            nodes_to_query.insert(distance(&node.id, &info_hash), node);
        }

        // 2. 迭代查询循环
        loop {
            // 选取 alpha 个最近且未查询过的节点
            let next_to_query: Vec<_> = nodes_to_query
                .values()
                .filter(|&n| !queried_nodes.contains(n))
                .take(ALPHA)
                .cloned()
                .collect();

            if next_to_query.is_empty() {
                println!("[DHT] 查询结束，未找到更多节点。");
                return Err(anyhow::anyhow!("未找到 Peers"));
            }

            let mut query_handles = Vec::new();
            for node in next_to_query {
                queried_nodes.insert(node.clone());
                query_handles.push(self.send_get_peers_query(node.addr, ByteBuf::from(info_hash.to_vec())));
            }

            // 并发发送查询并等待响应
            let results = futures::future::join_all(query_handles).await;

            for result in results {
                if let Ok(Some(response)) = result {
                    if let Some(data) = response.response_data {
                        // Case A: 找到 Peers!
                        if let Some(values) = data.values {
                            println!(
                                "[DHT] 成功！从 {} 找到 {} 个 Peers",
                                response.transaction_id.escape_ascii(),
                                values.len()
                            );
                            return Ok(Self::parse_compact_peers(&values)?);
                        }
                        // Case B: 找到更近的节点
                        if let Some(nodes_bytes) = &data.nodes {
                            for new_node in Self::parse_compact_nodes(&nodes_bytes)? {
                                nodes_to_query.insert(distance(&new_node.id, &info_hash), new_node);
                            }
                        }
                    }
                }
            }
        }
    }

    async fn send_get_peers_query(
        &self,
        addr: SocketAddr,
        info_hash: ByteBuf,
    ) -> anyhow::Result<Option<KrpcMessage>> {
        let transaction_id: [u8; 2] = rand::random();
        let message = KrpcMessage {
            transaction_id: ByteBuf::from(transaction_id.to_vec()),
            message_type: "q".to_string(),
            query_method: Some("get_peers".to_string()),
            arguments: Some(KrpcArgs {
                id: ByteBuf::from(self.my_id.to_vec()),
                info_hash: Some(info_hash),
                target: None,
            }),
            response_data: None,
        };

        let (tx, mut rx) = mpsc::channel(1);
        self.pending_queries
            .lock()
            .await
            .insert(message.transaction_id.clone(), tx);

        let encoded = serde_bencode::to_bytes(&message)?;
        self.socket.send_to(&encoded, addr).await?;

        // 等待最多 5 秒的响应
        match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
            Ok(Some(response)) => Ok(Some(response)),
            _ => Ok(None),
        }
    }

    async fn send_find_node_query(
        &self,
        addr: SocketAddr,
        target_id: ByteBuf,
    ) -> anyhow::Result<()> {
        let transaction_id: [u8; 2] = rand::random();
        let message = KrpcMessage {
            transaction_id: ByteBuf::from(transaction_id.to_vec()),
            message_type: "q".to_string(),
            query_method: Some("find_node".to_string()),
            arguments: Some(KrpcArgs {
                id: ByteBuf::from(self.my_id.to_vec()),
                target: Some(target_id),
                info_hash: None,
            }),
            response_data: None,
        };
        let encoded = serde_bencode::to_bytes(&message)?;
        self.socket.send_to(&encoded, addr).await?;
        Ok(())
    }

    fn parse_compact_nodes(bytes: &[u8]) -> anyhow::Result<Vec<Node>> {
        if bytes.len() % 26 != 0 {
            return Err(anyhow::anyhow!("紧凑型节点信息的长度无效"));
        }
        bytes
            .chunks_exact(26)
            .map(|chunk| {
                let id = chunk[0..20].try_into()?;
                let ip = Ipv4Addr::new(chunk[20], chunk[21], chunk[22], chunk[23]);
                let port = u16::from_be_bytes([chunk[24], chunk[25]]);
                Ok(Node {
                    id,
                    addr: SocketAddr::V4(SocketAddrV4::new(ip, port)),
                })
            })
            .collect()
    }

    fn parse_compact_peers(bytes_list: &[ByteBuf]) -> anyhow::Result<Vec<SocketAddrV4>> {
        let mut peers = Vec::new();
        for bytes in bytes_list {
            peers.extend(bytes.chunks_exact(6).map(|c| {
                SocketAddrV4::new(
                    Ipv4Addr::new(c[0], c[1], c[2], c[3]),
                    u16::from_be_bytes([c[4], c[5]]),
                )
            }));
        }
        Ok(peers)
    }
}

fn distance(id1: &[u8; 20], id2: &[u8; 20]) -> [u8; 20] {
    let mut res = [0u8; 20];
    for i in 0..20 {
        res[i] = id1[i] ^ id2[i];
    }
    res
}
