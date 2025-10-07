use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;

#[derive(Debug, Deserialize, Serialize)]
pub struct KrpcMessage {
    #[serde(rename = "t")]
    pub transaction_id: ByteBuf,
    #[serde(rename = "y")]
    pub message_type: String,
    #[serde(rename = "q", skip_serializing_if = "Option::is_none")]
    pub query_method: Option<String>,
    #[serde(rename = "a", skip_serializing_if = "Option::is_none")]
    pub arguments: Option<KrpcArgs>,
    #[serde(rename = "r", skip_serializing_if = "Option::is_none")]
    pub response_data: Option<KrpcResponseData>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct KrpcArgs {
    pub id: ByteBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ByteBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_hash: Option<ByteBuf>,
}

// 为响应数据创建一个更具体的结构体
#[derive(Debug, Deserialize, Serialize)]
pub struct KrpcResponseData {
    pub id: ByteBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nodes: Option<ByteBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<ByteBuf>>,
}
