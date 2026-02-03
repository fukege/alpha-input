import os
import struct
import shutil
import numpy as np
import lmdb
from transformers import AutoConfig, AutoModel

# 配置
MODEL_PATH = "../../gpt2"
LMDB_PATH = "../../model/embeddings_lmdb_v2"

def get_recommended_map_size(model_path):
    """
    通过读取 config.json 自动计算所需的最小 MAP_SIZE
    """
    print(f"正在读取模型配置: {model_path} ...")
    # 只加载配置，不加载权重，速度极快
    config = AutoConfig.from_pretrained(model_path, trust_remote_code=True)

    vocab_size = config.vocab_size
    hidden_size = config.hidden_size # 或者 config.d_model，取决于具体模型架构

    # 计算字节数: vocab_size * hidden_size * 4 (float32 是 4 字节)
    total_bytes = vocab_size * hidden_size * 4

    # LMDB 需要额外的空间存储 B+ 树索引和元数据
    # 建议预留 10% - 20% 的冗余空间，或者至少加个几十 MB
    recommended_size = int(total_bytes * 1.5)

    print(f"检测到词表: {vocab_size}, 维度: {hidden_size}")
    print(f"预计数据大小: {total_bytes / 1024 / 1024:.2f} MB")
    print(f"推荐 MAP_SIZE: {recommended_size / 1024 / 1024:.2f} MB")

    return recommended_size

def export_to_lmdb():
    # 1. 自动获取 MAP_SIZE
    map_size = get_recommended_map_size(MODEL_PATH)

    # 2. 加载模型权重
    print(f"正在加载模型权重...")
    model = AutoModel.from_pretrained(MODEL_PATH, torch_dtype="auto", trust_remote_code=True)
    embedding_layer = model.get_input_embeddings()
    embeddings = embedding_layer.weight.detach().cpu().numpy().astype(np.float32)

    # 3. 初始化 LMDB
    if os.path.exists(LMDB_PATH):
        shutil.rmtree(LMDB_PATH)

    env = lmdb.open(LMDB_PATH, map_size=map_size)

    # ... 后续写入逻辑保持不变 ...
    print("开始写入 LMDB...")
    with env.begin(write=True) as txn:
        for token_id in range(embeddings.shape[0]):
            key_bytes = struct.pack('<I', token_id)
            val_bytes = embeddings[token_id].tobytes()
            txn.put(key_bytes, val_bytes)

    env.close()
    print("导出完成！")

if __name__ == "__main__":
    export_to_lmdb()
