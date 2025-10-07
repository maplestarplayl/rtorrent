use std::{collections::VecDeque, net::SocketAddr};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Node {
    pub id: [u8; 20],
    pub addr: SocketAddr,
}

#[derive(Debug)]
pub struct RoutingTable {
    nodes: VecDeque<Node>,
    capacity: usize,
}

impl RoutingTable {
    pub fn new(capacity: usize) -> Self {
        Self {
            nodes: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn add(&mut self, node: Node) {
        if self.nodes.iter().any(|n| n.id == node.id) {
            return;
        }
        if self.nodes.len() >= self.capacity {
            self.nodes.pop_front();
        }
        self.nodes.push_back(node);
    }

    pub fn get_closet_nodes(&self, target: &[u8; 20], count: usize) -> Vec<Node> {
        let mut sorted_nodes: Vec<Node> = self.nodes.iter().cloned().collect();
        sorted_nodes.sort_unstable_by_key(|n| distance(&n.id, target));
        sorted_nodes.into_iter().take(count).collect()
    }
}

fn distance(id1: &[u8; 20], id2: &[u8; 20]) -> [u8; 20] {
    let mut res = [0u8; 20];
    for i in 0..20 {
        res[i] = id1[i] ^ id2[i];
    }
    res
}
